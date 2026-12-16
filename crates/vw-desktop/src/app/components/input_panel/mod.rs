pub(crate) mod acp_options;
pub(crate) mod agent_sessions;
pub(crate) mod attachment;
pub(crate) mod drop_area;
mod file_references;
mod file_search;
pub mod icons;
mod input_editor;
mod model_popover;
pub(crate) use model_popover::model_settings_action;
mod queue_panel;
mod quick_messages;
pub(crate) use quick_messages::fixed_project;
pub(crate) mod reasoning_selector;
mod send_controls;
mod slash_palette;
pub(crate) mod styles;
mod task_mode;
pub(crate) mod todo_panel;
pub(crate) mod usage;
mod usage_button;
#[cfg(not(target_arch = "wasm32"))]
mod voice_controls;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod voice_controls_tests;

pub(crate) const MODEL_POPOVER_SCROLL_ID: &str = "input_panel_model_popover_scroll";

#[cfg(test)]
#[path = "agent_sessions_tests.rs"]
mod agent_sessions_tests;
#[cfg(test)]
#[path = "drop_area_tests.rs"]
mod drop_area_tests;
#[cfg(test)]
#[path = "input_editor_tests.rs"]
mod input_editor_tests;
#[cfg(test)]
#[path = "model_popover_tests.rs"]
mod model_popover_tests;
#[cfg(test)]
#[path = "reasoning_selector_tests.rs"]
mod reasoning_selector_tests;
#[cfg(test)]
#[path = "send_controls_tests.rs"]
mod send_controls_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
#[path = "todo_panel_tests.rs"]
mod todo_panel_tests;

use crate::app::components::chat_panel::tool_selector::session_tool_selector_popover;

use crate::app::{App, Message, TodoPanelPlacement, message};
use file_references::{extract_file_mentions, render_file_references};
use iced::widget::{Space, button, container, row, text, tooltip};
use iced::{Alignment, Element};
use desktop_chat_view::panel::PanelPhase;
use send_controls::{
    cancel_button, pool_button, send_button, workflow_mode_button,
};
use task_mode::task_mode_form;

pub(super) fn session_tool_tab_button<'a>(
    app: &'a App,
    tab: crate::app::state::SessionToolSelectorTab,
) -> Element<'a, Message> {
    let runtime = app.current_session_runtime();
    let active_tab = runtime.visible_session_tool_selector_tab();
    let popover_open = app.popover_visibility.session_tool_selector;
    let highlight = desktop_chat_input::input_panel::panel::session_tool_tab_highlight(
        tab, popover_open, active_tab, &runtime.tool_selector,
    );
    let key = runtime.agent.as_deref().unwrap_or(crate::app::state::MAIN_AGENT_KEY);
    let label = runtime.employee_chat_label().unwrap_or_else(|| {
        desktop_chat_input::input_panel::panel::agent_label(
            key, runtime.agent_label.as_deref(), app.agents_settings.entries.iter().map(|entry| (entry.key.as_str(), entry.label.as_str())),
        )
    });
    let icon = (tab == crate::app::state::SessionToolSelectorTab::Agent).then(|| {
        use desktop_ui_controls::agent_icons;
        let profile_icon = app.agents_settings.entries.iter()
            .find(|entry| entry.key == key)
            .and_then(|entry| entry.icon.as_deref());
        let backend = runtime.acp_agent.as_deref();
        let backend_icon = backend.and_then(|backend| app.acp_settings.icons.get(backend))
            .map(String::as_str);
        agent_icons::profile(profile_icon, key, backend, backend_icon, 17.0)
            .or_else(|| backend.map(|backend| agent_icons::acp(backend_icon, backend, 17.0)))
    }).flatten();
    let picker = desktop_chat_input::input_panel::composer::Picker::new(
        (popover_open && active_tab == tab).then(|| session_tool_selector_popover(app, tab)),
        Message::View(message::ViewMessage::ClosePopovers),
    );
    desktop_chat_input::input_panel::panel::session_tool_tab_picker(
        crate::app::i18n::I18n::new(app.general_settings.desktop_locale),
        tab, highlight, label, icon, runtime.employee_portrait,
        Message::Chat(message::ChatMessage::OpenSessionToolSelectorTab(tab)),
        picker,
        None,
    )
}

pub(super) fn session_tool_tab_buttons<'a>(
    app: &'a App,
) -> (Element<'a, Message>, Option<Element<'a, Message>>, Element<'a, Message>) {
    let show_tools =
        app.current_session_runtime_ref().is_none_or(|runtime| runtime.acp_agent.is_none());
    (
        session_tool_tab_button(app, crate::app::state::SessionToolSelectorTab::Agent),
        show_tools.then(|| {
            session_tool_tab_button(app, crate::app::state::SessionToolSelectorTab::Tools)
        }),
        session_tool_tab_button(app, crate::app::state::SessionToolSelectorTab::Skills),
    )
}

pub(crate) fn skill_title(app: &App, skill_id: &str) -> String {
    let titles = app.skills_settings.catalog.iter().map(|skill| (skill.id.as_str(), skill.title.as_str()));
    #[cfg(not(target_arch = "wasm32"))]
    let titles = {
        let market = match &app.expert_hub.public_market.installed {
            crate::app::skill_hub::LoadState::Loaded(items) => Some(items.as_slice()),
            _ => None,
        };
        titles.chain(market.into_iter().flatten().map(|item| (item.id.as_str(), item.title.as_str())))
    };
    desktop_chat_input::input_panel::panel::skill_title(skill_id, titles)
}

pub(super) fn selected_context_card<'a>(
    app: &'a App,
    chrome: &desktop_theme::ChromeStyleOverrides,
) -> Option<Element<'a, Message>> {
    use crate::app::state::SessionToolSelectorTab;

    let summary = selected_context_summary(app)?;
    let selector = &app.current_session_runtime_ref()?.tool_selector;
    let tab = if selector.selected_manual_skills().is_empty()
        && selector.selected_shiju_skills().is_empty()
    {
        SessionToolSelectorTab::Tools
    } else {
        SessionToolSelectorTab::Skills
    };
    Some(desktop_chat_input::input_panel::panel::selected_context_card(
        crate::app::i18n::I18n::new(app.general_settings.desktop_locale),
        summary,
        chrome,
        Message::Chat(message::ChatMessage::OpenSessionToolSelectorTab(tab)),
        Message::Chat(message::ChatMessage::SessionManualContextCleared),
    ))
}

pub(super) fn selected_context_summary(app: &App) -> Option<String> {
    let Some(runtime) = app.current_session_runtime_ref() else {
        return None;
    };
    if !runtime.tool_selector.has_manual_context_selection() {
        return None;
    }

    let selected_tools = if runtime.acp_agent.is_none() {
        runtime.tool_selector.selected_manual_tools()
    } else {
        Vec::new()
    };
    let selected_skills = runtime.tool_selector.selected_manual_skills();
    let selected_shiju_skills = runtime.tool_selector.selected_shiju_skills();

    let tool_names = selected_tools
        .iter()
        .map(|tool_id| {
            crate::app::i18n::other::tool_name(
                crate::app::i18n::I18n::new(app.general_settings.desktop_locale),
                tool_id,
            )
        })
        .collect::<Vec<_>>();
    let skill_names =
        selected_skills.iter().map(|skill_id| skill_title(app, skill_id)).collect::<Vec<_>>();

    let shiju_names = selected_shiju_skills.iter().map(|selection| selection.display_name().to_string()).collect::<Vec<_>>();
    desktop_chat_input::input_panel::panel::selected_context_summary(
        crate::app::i18n::I18n::new(app.general_settings.desktop_locale), &tool_names, &skill_names, &shiju_names,
    )
}

pub(crate) fn composer_appearance(
    app: &App,
) -> desktop_chat_input::input_panel::composer::ComposerAppearance<'_> {
    let skin = app.appearance.active_theme_skin.as_ref();
    let background = skin.and_then(|skin| {
        let path = skin.chat_input_path.as_deref()?;
        let fit = crate::app::theme_catalog::PanelImageFit::parse(
            skin.chrome.chat_input_image_fit.as_deref(),
        )
        .unwrap_or_default();
        Some((path, fit))
    });
    desktop_chat_input::input_panel::composer::ComposerAppearance {
        hovered: false,
        chrome: crate::app::theme_catalog::resolve_chrome_style_from_skin(
            skin,
            &app.appearance.app_theme,
        ),
        background,
    }
}

fn combined_selector_button(app: &App) -> Element<'_, Message> {
    use desktop_chat_input::input_panel::{composer::Picker, composer_icons::ComposerIcon, panel};
    use crate::app::state::SessionToolSelectorTab as Tab;

    let runtime = app.current_session_runtime();
    let active = runtime.visible_session_tool_selector_tab();
    let open = app.popover_visibility.session_tool_selector;
    let highlight = [Tab::Agent, Tab::Tools, Tab::Skills].into_iter().any(|tab| {
        panel::session_tool_tab_highlight(tab, open, active, &runtime.tool_selector)
    });
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    let trigger = panel::composer_icon_toggle(
        ComposerIcon::Agent.svg(styles::BOTTOM_BAR_ICON_SIZE),
        i18n.__("会话控制"),
        highlight,
        Some(Message::Chat(message::ChatMessage::OpenSessionToolSelectorTab(active))),
    );
    Picker::new(
        open.then(|| super::chat_panel::tool_selector::combined_selector(app, active)),
        Message::View(message::ViewMessage::ClosePopovers),
    ).view(trigger)
}

pub fn view(app: &App) -> Element<'_, Message> {
    view_for_width(app, app.window_size.0)
}

pub fn view_for_width(app: &App, width: f32) -> Element<'_, Message> {
    use desktop_chat_input::input_panel::composer::Composer;
    let runtime = app.current_session_runtime_ref();
    let is_requesting = runtime.map(|r| r.request_lifecycle.is_requesting).unwrap_or(false);
    let submit_anim = runtime.map(|r| r.request_lifecycle.submit_anim).unwrap_or(0);
    let queue = runtime.map(|r| r.request_lifecycle.queue.as_slice()).unwrap_or_default();
    let fallback;
    let session = if let Some(runtime) = runtime {
        runtime
    } else {
        fallback = app.current_session_runtime();
        &fallback
    };
    let model = app.chat_model_for_send(session);
    let model_name = model.as_deref().unwrap_or_default();
    let input_editor = runtime.map(|r| &r.input_editor).unwrap_or(&app.session_state.input_editor);
    let full_access_enabled = app.current_session_full_access();
    let task_mode_enabled = runtime.is_some_and(|r| r.task_mode_enabled);
    let task_mode_priority = runtime.map(|r| r.task_mode_priority.as_str()).unwrap_or("999");
    let task_mode_model = runtime.map(|r| r.task_mode_model.as_str()).unwrap_or_default();
    let task_mode_executor = runtime.and_then(|r| r.task_mode_executor.clone());
    let task_mode_reasoning_effort = runtime.and_then(|r| r.task_mode_reasoning_effort);
    let has_permission_context = send_controls::has_permission_context(app);
    let mobile = app.mobile_layout.mode() == crate::app::state::LayoutMode::Mobile;
    let gutter = desktop_chat_view::panel::CONVERSATION_GUTTER;
    let compact = !mobile && width - gutter.left - gutter.right < 540.0;
    let model_toggle = model_popover::model_button(
        app, model_name, app.popover_visibility.model, compact,
    );
    let input =
        input_editor::build_input_editor(app, input_editor, is_requesting, task_mode_enabled);

    #[cfg(not(target_arch = "wasm32"))]
    let input = if voice_controls::main_draft(app) && matches!(
        app.voice.draft.phase,
        crate::app::message::voice_draft::Phase::Recording
            | crate::app::message::voice_draft::Phase::Transcribing
    ) {
        voice_controls::recording_bar(app)
    } else {
        input
    };

    let expanded = app.popover_visibility.model || app.popover_visibility.session_tool_selector
        || app.popover_visibility.acp || app.popover_visibility.usage;
    let model_btn = if !mobile && app.popover_visibility.model {
        desktop_chat_input::input_panel::model_views::with_model_popover(
            model_toggle,
            model_popover::model_popover_content(app, model_name),
            true,
            Message::View(message::ViewMessage::CloseModelPopover),
        )
    } else {
        model_toggle
    };
    let attach_btn = attachment::attachment_button(app, mobile);
    #[cfg(not(target_arch = "wasm32"))]
    let voice_btn = Some(voice_controls::view(app));
    #[cfg(target_arch = "wasm32")]
    let voice_btn = None;
    let (agent_tab_btn, tools_tab_btn, skills_tab_btn) = if compact {
        (combined_selector_button(app), None, None)
    } else {
        let (agent, tools, skills) = session_tool_tab_buttons(app);
        (agent, tools, Some(skills))
    };

    let acp_btn = app.session_state.active_session_id.as_ref().and_then(|_| acp_options::entry(app, runtime));
    #[cfg(not(target_arch = "wasm32"))]
    let acp_btn = if runtime.is_some_and(|runtime| runtime.is_employee_chat()) {
        (!crate::app::digital_employees::chat_picker::employee_locked(app)).then(|| {
            let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
            let label = container(iced::widget::text(i18n.__("更换员工")).size(13))
                .center_y(styles::BOTTOM_BAR_ICON_BUTTON_SIZE);
            iced::widget::button(label)
                .padding([0, 10])
                .style(super::system_settings_common::rounded_action_btn_style)
                .on_press(Message::Chat(message::ChatMessage::SessionAgentSelected(Some(
                    desktop_session::session::agent::EMPLOYEE_CHAT_PROFILE.into(),
                ))))
                .into()
        })
    } else {
        acp_btn
    };
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    let permission_change_allowed = desktop_chat_input::input_panel::send_controls::permission_change_allowed(
        has_permission_context,
        runtime.is_some_and(|r| r.full_access_saving),
        runtime.is_some_and(|r| r.draft.is_some()),
        is_requesting,
    );
    let close_mode = Message::View(message::ViewMessage::CloseModePopover);
    let permission_mode = desktop_chat_input::input_panel::send_controls::permission_mode(
        i18n,
        permission_change_allowed,
        full_access_enabled,
        app.popover_visibility.mode,
        Message::View(message::ViewMessage::ToggleModePopover),
        close_mode.clone(),
        Message::Batch(vec![
            close_mode,
            Message::Chat(message::ChatMessage::ToggleFullAccessPermission),
        ]),
    );
    let is_new_chat = super::chat_panel::phase(app) == PanelPhase::Empty;
    let context = [quick_messages::workspace(app), permission_mode]
        .into_iter()
        .chain(quick_messages::recommendations(app, is_new_chat))
        .collect();
    let workflow_btn = runtime
        .is_none_or(|r| r.supports_workflow_mode())
        .then(|| workflow_mode_button(i18n, runtime.is_some_and(|r| r.workflow_mode_enabled)));
    let input_text = input_editor.text().to_string();
    let enabled = desktop_chat_input::input_panel::send_controls::has_sendable_input(&input_text, !app.session_state.files.is_empty());
    let selected_task_model = app.task_model_for_send(task_mode_model);
    let can_send = enabled && (if task_mode_enabled {
        selected_task_model.is_some()
    } else {
        model.is_some()
            || session.is_employee_chat()
            || (session.acp_agent.is_some() && session.acp_model_source
                == vw_api_acp_model::acp_model_source::AcpModelSource::CliLocal)
            || session.pending_media_model.is_some()
    } || desktop_session::message::chat::session::parse_inline_mode_command(&input_text).is_some());
    let usage_btn = usage_button::usage_button(app);
    let pool_btn = if task_mode_enabled {
        Some(pool_button(
            crate::app::i18n::I18n::new(app.general_settings.desktop_locale),
            enabled && selected_task_model.is_some(),
            task_mode_enabled,
            input_text.clone(),
            task_mode_priority.to_string(),
            selected_task_model.unwrap_or_default().to_owned(),
            task_mode_reasoning_effort,
        ))
    } else {
        None
    };
    let send = send_button(app, enabled, can_send, is_requesting);
    let cancel = if is_requesting {
        Some(cancel_button(crate::app::i18n::I18n::new(app.general_settings.desktop_locale), submit_anim))
    } else {
        None
    };

    let bottom_bar = desktop_chat_input::input_panel::layout::controls(
        crate::app::i18n::I18n::new(app.general_settings.desktop_locale),
        desktop_chat_input::input_panel::layout::Controls {
            agent_tab_btn, skills_tab_btn, workflow_btn, model_btn, usage_btn, attach_btn, voice_btn, send, tools_tab_btn, acp_btn, pool_btn, cancel,
            mobile_model_content: if mobile && expanded { model_popover::model_popover_content(app, model_name) } else { Space::new().into() },
        }, mobile,
        expanded,
        task_mode_enabled,
        Message::View(message::ViewMessage::ToggleModelPopover),
        Message::View(message::ViewMessage::ClosePopovers),
    );

    let task_mode_form = task_mode_enabled.then(|| {
        task_mode_form(
            app,
            task_mode_enabled,
            task_mode_priority,
            task_mode_model,
            task_mode_executor,
            task_mode_reasoning_effort,
        )
    });
    let file_mentions = extract_file_mentions(&input_text);

    let file_refs = (!file_mentions.is_empty()).then(|| {
        render_file_references(i18n, &file_mentions, app.input_suggestions.file_ref_hovered_index)
    });
    let attachment_strip = attachment::attachment_strip(app);
    let todo_items: &[todo_types::Todo] = if app.todo_state.chat_todo_session_id == app.session_state.active_session_id
    {
        app.todo_state.chat_todo_items.as_slice()
    } else {
        &[]
    };

    use desktop_chat_input::input_panel::layout::{supplement, Supplement};
    let supplement = supplement(!todo_items.is_empty(), app.todo_state.chat_todo_placement == TodoPanelPlacement::InputBottom, !queue.is_empty(), task_mode_enabled);
    let todo_panel = (supplement == Supplement::Todo).then(|| todo_panel::todo_panel(
        app, todo_items, submit_anim, todo_panel::TodoPanelSurface::InputBottom,
    ));
    let queue_panel = (supplement == Supplement::Queue).then(||
        queue_panel::queue_panel(crate::app::i18n::I18n::new(app.general_settings.desktop_locale), queue, is_requesting));
    let mut composer = Composer::new(input, composer_appearance(app));
    composer.toolbar = bottom_bar;
    composer.context = context;
    composer.attachment_strip = attachment_strip;
    composer.file_refs = file_refs;
    composer.header = task_mode_form;
    let knowledge = desktop_chat_input::input_panel::knowledge::view(
        i18n, &session.tool_selector.knowledge, app.popover_visibility.knowledge,
        desktop_session::message::chat::selection::knowledge_unavailable(session), width,
    ).map(|event| Message::Chat(message::ChatMessage::SessionKnowledge(event)));
    composer.context_card = Some(iced::widget::column![knowledge]
        .push_maybe(selected_context_card(app, &composer.appearance.chrome)).into());
    composer.todo_panel = todo_panel;
    composer.queue_panel = queue_panel;
    let file_search_content: Element<'_, Message> = if app.input_suggestions.show_file_search {
        file_search::file_search_overlay(app)
    } else {
        Space::new().into()
    };
    let slash_palette_content: Element<'_, Message> = if app.input_suggestions.show_slash_palette {
        slash_palette::slash_palette_overlay(app)
    } else {
        Space::new().into()
    };

    desktop_chat_input::input_panel::layout::view(
        composer,
        desktop_chat_input::input_panel::layout::Surface {
            file_search: file_search_content, slash_palette: slash_palette_content,
            show_file_search: app.input_suggestions.show_file_search, show_slash_palette: app.input_suggestions.show_slash_palette,
            dragging: !app.file_tree_interaction.dragging_file_paths.is_empty()
                || !app.file_tree_interaction.pending_drop_file_paths.is_empty(),
            input_drop_hovered: app.file_tree_interaction.input_drop_hovered,
            #[cfg(not(target_arch = "wasm32"))]
            voice: super::voice_chat::local_inline(app),
            #[cfg(target_arch = "wasm32")]
            voice: None,
            quick_messages: quick_messages::view(app, is_new_chat),
            companion: companion_button(app, mobile),
            subagent_summary: crate::app::subagents::summary(app),
        },
        desktop_chat_input::input_panel::layout::SurfaceMessages {
            close_file_search: Message::Chat(message::ChatMessage::FileSearchInputChanged(String::new())),
            close_slash_palette: Message::Chat(message::ChatMessage::SlashPaletteClosed),
            drop: Message::Chat(message::ChatMessage::InputAreaDragDrop),
            hover: (Message::Chat(message::ChatMessage::InputAreaDragHoverChanged(true)),
                    Message::Chat(message::ChatMessage::InputAreaDragHoverChanged(false))),
            native_drop: |path| Message::View(message::ViewMessage::DroppedFilePath(path.to_string_lossy().into_owned())),
        },
    )
}

fn companion_button(app: &App, mobile: bool) -> Option<Element<'static, Message>> {
    use desktop_task_board::pet_state::TaskPetAvatarKind;

    let avatar = app.pet_state.task_pet_avatar_kind;
    if avatar == TaskPetAvatarKind::None {
        return None;
    }
    let size = match super::chat_panel::phase(app) {
        PanelPhase::Empty => if mobile { 44.0 } else { 66.0 },
        PanelPhase::Started => if mobile { 27.0 } else { 34.0 },
        PanelPhase::Loading => return None,
    };

    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    let control = button(super::task_pet::composer_avatar(avatar, size))
        .padding([0, 4])
        .style(|theme, status| {
            let mut style = super::system_settings_common::rounded_action_btn_style(theme, status);
            if matches!(status, button::Status::Active | button::Status::Hovered) {
                style.background = None;
            }
            style.border.width = 0.0;
            style.border.radius = 16.0.into();
            style
        })
        .on_press(Message::View(message::ViewMessage::OpenSystemSettingsTarget(
            desktop_settings_shell::search::SystemSettingsSearchTarget::General(
                crate::app::state::GeneralSettingsTab::Companion,
            ),
        )));

    Some(
        tooltip(
            control,
            container(text(i18n.__("选择智能伙伴")).size(12))
                .padding([6, 8])
                .style(desktop_ui_controls::tooltip::tooltip_dark_style),
            tooltip::Position::Top,
        )
        .gap(6)
        .snap_within_viewport(true)
        .into(),
    )
}

fn slice_message(message: desktop_chat_input::input_panel::slice_message::Message) -> Message {
    use desktop_chat_input::input_panel::slice_message::Message as Local;
    Message::Chat(match message {
        Local::RemoveFileReference(v) => message::ChatMessage::RemoveFileReference(v),
        Local::FileReferenceHoverChanged(v) => message::ChatMessage::FileReferenceHoverChanged(v),
        Local::FileSearchSelect(v) => message::ChatMessage::FileSearchSelect(v),
        Local::SlashPaletteNavigateUp => message::ChatMessage::SlashPaletteNavigateUp,
        Local::SlashPaletteNavigateDown => message::ChatMessage::SlashPaletteNavigateDown,
        Local::SlashPaletteSelectCurrent => message::ChatMessage::SlashPaletteSelectCurrent,
        Local::SlashPaletteClosed => message::ChatMessage::SlashPaletteClosed,
        Local::FileSearchNavigateUp => message::ChatMessage::FileSearchNavigateUp,
        Local::FileSearchNavigateDown => message::ChatMessage::FileSearchNavigateDown,
        Local::FileSearchSelectCurrent => message::ChatMessage::FileSearchSelectCurrent,
        Local::FileSearchInputChanged(v) => message::ChatMessage::FileSearchInputChanged(v),
        Local::PasteIntoInput => message::ChatMessage::PasteIntoInput,
        Local::SendPressed => message::ChatMessage::SendPressed,
        Local::InputEditorAction(v) => message::ChatMessage::InputEditorAction(v),
        Local::OpenInputContextMenu { x, y } => message::ChatMessage::OpenInputContextMenu { x, y },
        Local::CloseInputContextMenu => message::ChatMessage::CloseInputContextMenu,
        Local::CopyInputSelection => message::ChatMessage::CopyInputSelection,
        Local::CutInputSelection => message::ChatMessage::CutInputSelection,
        Local::SelectAllInput => message::ChatMessage::SelectAllInput,
        Local::QueueGuide(v) => message::ChatMessage::QueueGuide(v),
        Local::QueueImagePreview { path, created_ms } => {
            #[cfg(not(target_arch = "wasm32"))]
            return crate::app::chat_image_preview::open(
                crate::app::chat_image_preview::Source::Queued { path, created_ms },
            );
            #[cfg(target_arch = "wasm32")]
            {
                let _ = (path, created_ms);
                return Message::None;
            }
        }
        Local::QueueEdit(v) => message::ChatMessage::QueueEdit(v),
        Local::QueueCopy(v) => message::ChatMessage::QueueCopy(v),
        Local::QueueUp(v) => message::ChatMessage::QueueUp(v),
        Local::QueueDown(v) => message::ChatMessage::QueueDown(v),
        Local::QueueRemove(v) => message::ChatMessage::QueueRemove(v),
    })
}
