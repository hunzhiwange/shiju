pub(crate) mod acp_options;
pub(crate) mod agent_sessions;
pub(crate) mod attachment;
pub(crate) mod drop_area;
mod file_search;
pub mod icons;
mod input_editor;
mod model_popover;
mod pane;
pub(crate) use model_popover::model_settings_action;
pub(crate) use pane::ComposerPane;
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
use desktop_chat_input::input_panel::input_editor::ContextTag;
use desktop_chat_tools::state::ManualContextItem;
use desktop_chat_view::panel::PanelPhase;
use iced::widget::{Space, button, container, row, text, tooltip};
use iced::{Alignment, Element};
use send_controls::{cancel_button, pool_button, send_button, workflow_mode_button};
use task_mode::task_mode_form;

fn session_tool_tab_button<'a>(
    app: &'a App,
    runtime: &crate::app::state::SessionRuntimeState,
    popover_open: bool,
    tab: crate::app::state::SessionToolSelectorTab,
) -> Element<'a, Message> {
    let active_tab = runtime.visible_session_tool_selector_tab();
    let highlight = desktop_chat_input::input_panel::panel::session_tool_tab_highlight(
        tab,
        popover_open,
        active_tab,
        &runtime.tool_selector,
    );
    let picker = desktop_chat_input::input_panel::composer::Picker::new(
        (popover_open && active_tab == tab).then(|| session_tool_selector_popover(app, tab)),
        Message::View(Box::new(message::ViewMessage::ClosePopovers)),
    );
    desktop_chat_input::input_panel::panel::session_tool_tab_picker(
        crate::app::i18n::I18n::new(app.general_settings.desktop_locale),
        tab,
        highlight,
        String::new(),
        None,
        None,
        Message::Chat(Box::new(message::ChatMessage::OpenSessionToolSelectorTab(tab))),
        picker,
        None,
    )
}

fn session_tool_tab_buttons<'a>(
    app: &'a App,
    runtime: &crate::app::state::SessionRuntimeState,
    open: bool,
) -> (Element<'a, Message>, Option<Element<'a, Message>>) {
    let show_tools = runtime.acp_agent.is_none();
    (
        session_tool_tab_button(
            app,
            runtime,
            open,
            crate::app::state::SessionToolSelectorTab::Skills,
        ),
        show_tools.then(|| {
            session_tool_tab_button(
                app,
                runtime,
                open,
                crate::app::state::SessionToolSelectorTab::Tools,
            )
        }),
    )
}

pub(crate) fn skill_title(app: &App, skill_id: &str) -> String {
    let titles =
        app.skills_settings.catalog.iter().map(|skill| (skill.id.as_str(), skill.title.as_str()));
    #[cfg(not(target_arch = "wasm32"))]
    let titles = {
        let market = match &app.expert_hub.public_market.installed {
            crate::app::skill_hub::LoadState::Loaded(items) => Some(items.as_slice()),
            _ => None,
        };
        titles
            .chain(market.into_iter().flatten().map(|item| (item.id.as_str(), item.title.as_str())))
    };
    desktop_chat_input::input_panel::panel::skill_title(skill_id, titles)
}

fn selected_context_tags(app: &App, pane: ComposerPane<'_>) -> Vec<ContextTag> {
    let Some(runtime) = pane.runtime else { return Vec::new() };
    let selector = &runtime.tool_selector;
    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    let tag = |item, label| {
        let byte = selector.context_position(&item).map(|(at, _)| at).unwrap_or_else(|| {
            desktop_session::session::agent::cursor_byte(
                &runtime.input_editor.text(),
                runtime.input_editor.cursor().position,
            )
        });
        let after_cursor = selector.context_after_cursor() == Some(&item);
        let selected = selector.selected_tags().contains(&item);
        ContextTag { item, label, byte, after_cursor, selected }
    };
    let mut tags = Vec::new();
    if runtime.acp_agent.is_none() {
        tags.extend(selector.selected_manual_tools().into_iter().map(|id| {
            let label = crate::app::i18n::other::tool_name(i18n, &id);
            tag(ManualContextItem::Tool(id), label)
        }));
    }
    tags.extend(selector.selected_manual_skills().into_iter().map(|id| {
        let title = skill_title(app, &id);
        let label = if title.trim().is_empty() { id.clone() } else { title };
        tag(ManualContextItem::Skill(id), label)
    }));
    tags.extend(selector.selected_shiju_skills().into_iter().map(|selection| {
        let title = selection.display_name();
        let label = if title.trim().is_empty() { selection.slug() } else { title };
        tag(ManualContextItem::Shiju(selection.skill_id()), label.to_owned())
    }));
    tags.sort_by_key(|tag| selector.context_position(&tag.item));
    tags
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
    use super::top_bar::{ChatLayout, chat_layout};
    let layout = chat_layout(app);
    let mut chrome = crate::app::theme_catalog::resolve_chrome_style_from_skin(
        skin,
        &app.appearance.app_theme,
    );
    match layout {
        ChatLayout::XpClassic => {
            chrome.radius_px = Some(0.0);
            chrome.input_bg = Some(iced::Color::WHITE);
            chrome.input_border = Some(iced::Color::from_rgb8(128, 128, 128));
            chrome.chat_input_alpha = Some(1.0);
        }
        ChatLayout::Speed => {
            chrome.radius_px = Some(6.0);
            chrome.chat_input_alpha = Some(0.97);
        }
        ChatLayout::Pursuit
        | ChatLayout::Tactical
        | ChatLayout::CounterStrike
        | ChatLayout::AvaWarfare
        | ChatLayout::Dota1
        | ChatLayout::Dota2 => {
            chrome.radius_px = Some(1.0);
            chrome.chat_input_alpha = Some(0.96);
        }
        ChatLayout::Wechat => {
            let paper = app.appearance.app_theme.palette().background;
            chrome.radius_px = Some(0.0);
            chrome.input_bg = Some(paper);
            chrome.input_border = Some(paper);
            chrome.chat_input_alpha = Some(1.0);
        }
        ChatLayout::Ttplayer => {
            chrome.radius_px = Some(3.0);
            chrome.chat_input_alpha = Some(1.0);
        }
        ChatLayout::Qq2009 => chrome.radius_px = Some(2.0),
        ChatLayout::Standard => {}
    }
    desktop_chat_input::input_panel::composer::ComposerAppearance {
        hovered: false,
        chrome,
        background: if matches!(layout, ChatLayout::XpClassic | ChatLayout::Wechat | ChatLayout::Ttplayer) { None } else { background },
        glass: (layout == ChatLayout::Standard).then(|| app.appearance.glass_tokens.clone()),
        rim_texture: if matches!(layout, ChatLayout::XpClassic | ChatLayout::Wechat | ChatLayout::Ttplayer) {
            None
        } else {
            app.appearance.rim_texture_handle.clone()
        },
        ambient_phase: app.effective_ambient_glow_phase(),
    }
}

pub fn view(app: &App) -> Element<'_, Message> {
    view_for_width(app, app.window_size.0)
}

pub fn view_for_width(app: &App, width: f32) -> Element<'_, Message> {
    view_for_pane(app, width, ComposerPane::active(app))
}

pub(crate) fn view_for_pane<'a>(
    app: &'a App,
    width: f32,
    pane: ComposerPane<'a>,
) -> Element<'a, Message> {
    use desktop_chat_input::input_panel::composer::Composer;
    let runtime = pane.runtime;
    let visibility = if pane.focused { app.popover_visibility } else { Default::default() };
    let files = pane.files(app);
    let is_requesting = runtime.map(|r| r.request_lifecycle.is_requesting).unwrap_or(false);
    let submit_anim = runtime.map(|r| r.request_lifecycle.submit_anim).unwrap_or(0);
    let queue = runtime.map(|r| r.request_lifecycle.queue.as_slice()).unwrap_or_default();
    let fallback;
    let session = if let Some(runtime) = runtime {
        runtime
    } else {
        fallback = if pane.focused { app.current_session_runtime() } else { Default::default() };
        &fallback
    };
    let forced = app.forced_model_for(pane.session, runtime);
    let forced_model = forced.is_some();
    let model = app.chat_model_for_runtime(session, forced);
    let model_name = model.as_deref().unwrap_or_default();
    let input_editor = pane.editor(app);
    let full_access_enabled = app.session_full_access(
        pane.session.unwrap_or(crate::app::session::EMPTY_SESSION_ID),
        runtime,
    );
    let task_mode_enabled = runtime.is_some_and(|r| r.task_mode_enabled);
    let task_mode_priority = runtime.map(|r| r.task_mode_priority.as_str()).unwrap_or("999");
    let task_mode_model = runtime.map(|r| r.task_mode_model.as_str()).unwrap_or_default();
    let task_mode_executor = runtime.and_then(|r| r.task_mode_executor.clone());
    let task_mode_reasoning_effort = runtime.and_then(|r| r.task_mode_reasoning_effort);
    let has_permission_context = if pane.focused {
        send_controls::has_permission_context(app)
    } else {
        pane.project.is_some()
    };
    let mobile = app.mobile_layout.mode() == crate::app::state::LayoutMode::Mobile;
    let gutter = desktop_chat_view::panel::CONVERSATION_GUTTER;
    let compact = !mobile && width - gutter.left - gutter.right < 540.0;
    let model_toggle =
        model_popover::model_button(app, pane, model_name, forced_model, visibility.model, compact);
    let tags = selected_context_tags(app, pane);
    let selection_count = tags.len();
    let input = input_editor::build_input_editor(app, pane, is_requesting, tags);

    #[cfg(not(target_arch = "wasm32"))]
    let input = if pane.focused
        && voice_controls::main_draft(app)
        && matches!(
            app.voice.draft.phase,
            crate::app::message::voice_draft::Phase::Recording
                | crate::app::message::voice_draft::Phase::Transcribing
        ) {
        voice_controls::recording_bar(app)
    } else {
        input
    };

    let expanded =
        visibility.model || visibility.session_tool_selector || visibility.acp || visibility.usage;
    let model_btn = if !mobile && visibility.model {
        desktop_chat_input::input_panel::model_views::with_model_popover(
            model_toggle,
            model_popover::model_popover_content(app, model_name),
            true,
            Message::View(Box::new(message::ViewMessage::CloseModelPopover)),
        )
    } else {
        model_toggle
    };
    let attach_btn = attachment::attachment_button(app, mobile, files, visibility.file);
    #[cfg(not(target_arch = "wasm32"))]
    let voice_btn = Some(voice_controls::view(app, pane.focused));
    #[cfg(target_arch = "wasm32")]
    let voice_btn = None;
    let (skills_tab_btn, tools_tab_btn) =
        session_tool_tab_buttons(app, session, visibility.session_tool_selector);

    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    #[cfg(not(target_arch = "wasm32"))]
    let change_employee_btn = (runtime.is_some_and(|runtime| runtime.is_employee_chat())
        && (!pane.focused || !crate::app::digital_employees::chat_picker::employee_locked(app)))
    .then(|| {
        let label = container(iced::widget::text(i18n.__("更换员工")).size(13))
            .center_y(styles::BOTTOM_BAR_ICON_BUTTON_SIZE);
        iced::widget::button(label)
            .padding([0, 10])
            .style(super::system_settings_common::rounded_action_btn_style)
            .on_press(Message::Chat(Box::new(message::ChatMessage::SessionAgentSelected(Some(
                desktop_session::session::agent::EMPLOYEE_CHAT_PROFILE.into(),
            )))))
            .into()
    });
    #[cfg(target_arch = "wasm32")]
    let change_employee_btn = None;
    let permission_change_allowed =
        desktop_chat_input::input_panel::send_controls::permission_change_allowed(
            has_permission_context,
            runtime.is_some_and(|r| r.full_access_saving),
            runtime.is_some_and(|r| r.draft.is_some()),
            is_requesting,
        );
    let close_mode = Message::View(Box::new(message::ViewMessage::CloseModePopover));
    let permission_mode = desktop_chat_input::input_panel::send_controls::permission_mode(
        i18n,
        permission_change_allowed,
        full_access_enabled,
        visibility.mode,
        Message::View(Box::new(message::ViewMessage::ToggleModePopover)),
        close_mode.clone(),
        Message::Batch(vec![
            close_mode,
            Message::Chat(Box::new(message::ChatMessage::ToggleFullAccessPermission)),
        ]),
    );
    let shortcuts = quick_messages::input(app, pane);
    let context = [quick_messages::workspace(app, shortcuts), permission_mode]
        .into_iter()
        .chain(quick_messages::recommendations(shortcuts, pane))
        .collect();
    let workflow_btn = runtime
        .is_none_or(|r| r.supports_workflow_mode())
        .then(|| workflow_mode_button(i18n, runtime.is_some_and(|r| r.workflow_mode_enabled)));
    let input_text = input_editor.text().to_string();
    let mut composer = Composer::new(input, composer_appearance(app));
    let has_selection =
        selection_count > 0 && !session.is_employee_chat() && session.pending_media_model.is_none();
    let enabled = has_selection
        || desktop_chat_input::input_panel::send_controls::has_sendable_input(
            &input_text,
            !files.is_empty(),
        );
    let selected_task_model = app.task_model_for_send(task_mode_model).filter(|_| {
        !task_mode_enabled
            || !pane.focused
            || crate::app::message::chat::input::task_mode::ready(app)
    });
    let can_send = enabled
        && (if task_mode_enabled {
            selected_task_model.is_some()
        } else {
            model.is_some()
                || session.is_employee_chat()
                || (session.acp_agent.is_some()
                    && session.acp_model_source
                        == vw_api_acp_model::acp_model_source::AcpModelSource::CliLocal)
                || session.pending_media_model.is_some()
        } || desktop_session::message::chat::session::parse_inline_mode_command(&input_text)
            .is_some());
    let usage_btn = usage_button::usage_button(app, pane, model_name);
    let pool_btn = if task_mode_enabled {
        let pool = pool_button(
            crate::app::i18n::I18n::new(app.general_settings.desktop_locale),
            enabled && selected_task_model.is_some(),
            task_mode_enabled,
            input_text.clone(),
            task_mode_priority.to_string(),
            selected_task_model.unwrap_or_default().to_owned(),
            task_mode_reasoning_effort,
        );
        // Like Enter, let prepare_send_input compose and consume the selection once.
        Some(if has_selection {
            pool.map(|_| Message::Chat(Box::new(message::ChatMessage::SendPressed)))
        } else {
            pool
        })
    } else {
        None
    };
    let send = send_button(app, session, visibility.send_mode, enabled, can_send, is_requesting);
    let cancel = if is_requesting {
        Some(cancel_button(
            crate::app::i18n::I18n::new(app.general_settings.desktop_locale),
            submit_anim,
        ))
    } else {
        None
    };

    let skills_tab_btn = if selection_count > 1 {
        let clear = desktop_chat_input::input_panel::panel::bottom_bar_round_toggle(
            desktop_ui_controls::composer_icons::ComposerIcon::Close.svg(14.0).into(),
            i18n.__("清除已选工具与技能"),
            Message::Chat(Box::new(message::ChatMessage::SessionManualContextCleared)),
        );
        row![skills_tab_btn, clear].align_y(Alignment::Center).spacing(4).into()
    } else {
        skills_tab_btn
    };
    let bottom_bar = desktop_chat_input::input_panel::layout::controls(
        crate::app::i18n::I18n::new(app.general_settings.desktop_locale),
        desktop_chat_input::input_panel::layout::Controls {
            compact,
            skills_tab_btn,
            workflow_btn,
            model_btn,
            usage_btn,
            attach_btn,
            voice_btn,
            send,
            tools_tab_btn,
            change_employee_btn,
            pool_btn,
            cancel,
            mobile_model_content: if mobile && expanded {
                model_popover::model_popover_content(app, model_name)
            } else {
                Space::new().into()
            },
        },
        mobile,
        expanded,
        task_mode_enabled,
        Message::View(Box::new(message::ViewMessage::ToggleModelPopover)),
        Message::View(Box::new(message::ViewMessage::ClosePopovers)),
    );

    let task_mode_form = task_mode_enabled.then(|| {
        task_mode_form(
            app,
            pane,
            task_mode_enabled,
            task_mode_priority,
            task_mode_model,
            task_mode_executor,
            task_mode_reasoning_effort,
        )
    });
    let attachment_strip = attachment::attachment_strip(app, files, pane.focused);
    let todo_items: &[todo_types::Todo] = if pane.focused
        && app.todo_state.chat_todo_session_id == app.session_state.active_session_id
    {
        app.todo_state.chat_todo_items.as_slice()
    } else {
        &[]
    };

    use desktop_chat_input::input_panel::layout::{Supplement, supplement};
    let supplement = supplement(
        !todo_items.is_empty(),
        app.todo_state.chat_todo_placement == TodoPanelPlacement::InputBottom,
        !queue.is_empty(),
        task_mode_enabled,
    );
    let todo_panel = (supplement == Supplement::Todo).then(|| {
        todo_panel::todo_panel(
            app,
            todo_items,
            submit_anim,
            todo_panel::TodoPanelSurface::InputBottom,
        )
    });
    let queue_panel = (supplement == Supplement::Queue).then(|| {
        queue_panel::queue_panel(
            crate::app::i18n::I18n::new(app.general_settings.desktop_locale),
            queue,
            is_requesting,
        )
    });
    composer.toolbar = bottom_bar;
    if matches!(super::top_bar::chat_layout(app),
        super::top_bar::ChatLayout::Wechat | super::top_bar::ChatLayout::Qq2009)
    {
        composer = composer.tools_above_input();
    }
    composer.context = context;
    composer.attachment_strip = attachment_strip;
    composer.header = task_mode_form;
    composer.todo_panel = todo_panel;
    composer.queue_panel = queue_panel;
    let show_file_search = pane.focused
        && app.input_suggestions.show_file_search
        && (app.input_suggestions.mentions.is_none()
            || crate::app::message::chat::input::file_search::current_menu(app).is_some());
    let show_slash_palette = pane.focused && app.input_suggestions.show_slash_palette;
    let file_search_content: Element<'_, Message> =
        if show_file_search { file_search::file_search_overlay(app) } else { Space::new().into() };
    let slash_palette_content: Element<'_, Message> = if show_slash_palette {
        slash_palette::slash_palette_overlay(app)
    } else {
        Space::new().into()
    };

    desktop_chat_input::input_panel::layout::view(
        composer,
        desktop_chat_input::input_panel::layout::Surface {
            file_search: file_search_content,
            slash_palette: slash_palette_content,
            show_file_search,
            show_slash_palette,
            picking_mention_model: show_file_search
                && app.input_suggestions.mention_picker.is_some(),
            dragging: pane.focused
                && (!app.file_tree_interaction.dragging_file_paths.is_empty()
                    || !app.file_tree_interaction.pending_drop_file_paths.is_empty()),
            input_drop_hovered: pane.focused && app.file_tree_interaction.input_drop_hovered,
            #[cfg(not(target_arch = "wasm32"))]
            voice: pane.focused.then(|| super::voice_chat::local_inline(app)).flatten(),
            #[cfg(target_arch = "wasm32")]
            voice: None,
            quick_messages: quick_messages::view(shortcuts, pane),
            companion: companion_button(app, mobile, pane.phase),
            subagent_summary: pane.focused.then(|| crate::app::subagents::summary(app)).flatten(),
        },
        desktop_chat_input::input_panel::layout::SurfaceMessages {
            close_file_search: Message::Chat(Box::new(message::ChatMessage::FileSearchInputChanged(
                String::new(),
            ))),
            close_slash_palette: Message::Chat(Box::new(message::ChatMessage::SlashPaletteClosed)),
            drop: Message::Chat(Box::new(message::ChatMessage::InputAreaDragDrop)),
            hover: (
                Message::Chat(Box::new(message::ChatMessage::InputAreaDragHoverChanged(true))),
                Message::Chat(Box::new(message::ChatMessage::InputAreaDragHoverChanged(false))),
            ),
            native_drop: |path| {
                Message::View(Box::new(message::ViewMessage::DroppedFilePath(
                    path.to_string_lossy().into_owned(),
                )))
            },
        },
    )
}

fn companion_button(
    app: &App,
    mobile: bool,
    phase: PanelPhase,
) -> Option<Element<'static, Message>> {
    use desktop_task_board::pet_state::TaskPetAvatarKind;

    let avatar = app.pet_state.task_pet_avatar_kind;
    if avatar == TaskPetAvatarKind::None {
        return None;
    }
    let size = match phase {
        PanelPhase::Empty => {
            if mobile {
                44.0
            } else {
                66.0
            }
        }
        PanelPhase::Started => {
            if mobile {
                27.0
            } else {
                34.0
            }
        }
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
        .on_press(Message::View(Box::new(message::ViewMessage::OpenSystemSettingsTarget(
            desktop_settings_shell::search::SystemSettingsSearchTarget::General(
                crate::app::state::GeneralSettingsTab::Companion,
            ),
        ))));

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
    Message::Chat(Box::new(match message {
        Local::OpenFileReference(path) => message::ChatMessage::Mention(
            desktop_session::message::chat::input::popovers::MentionEvent::OpenFile(path),
        ),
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
    }))
}

pub(crate) fn sent_references<'a>(
    app: &'a App,
    idx: usize,
    refs: desktop_chat_view::message_view::text::UserReferences,
) -> Option<Element<'a, Message>> {
    use desktop_chat_input::input_panel::input_editor::{ReferenceLink, sent_references};
    use desktop_session::message::chat::input::popovers::MentionEvent;
    use desktop_ui_controls::selectable_text::markdown_selection::{Selection, area};

    let i18n = crate::app::i18n::I18n::new(app.general_settings.desktop_locale);
    let tags = refs
        .tags
        .into_iter()
        .map(|(item, byte)| {
            let label = match &item {
                ManualContextItem::Tool(id) => crate::app::i18n::other::tool_name(i18n, id),
                ManualContextItem::Skill(id) => skill_title(app, id),
                ManualContextItem::Shiju(id) => {
                    #[cfg(not(target_arch = "wasm32"))]
                    if let crate::app::skill_hub::LoadState::Loaded(skills) =
                        &app.expert_hub.installed
                        && let Some(skill) = skills.iter().find(|skill| skill.skill_id == *id)
                    {
                        return ContextTag {
                            item,
                            byte,
                            label: skill.name.clone(),
                            after_cursor: false,
                            selected: false,
                        };
                    }
                    id.to_string()
                }
            };
            ContextTag { item, label, byte, after_cursor: false, selected: false }
        })
        .collect();
    let selection = Selection::default();
    let content = sent_references(
        &refs.body,
        tags,
        refs.agent_offsets,
        &app.theme(),
        selection.clone(),
        |link| {
            Message::Chat(Box::new(message::ChatMessage::Mention(match link {
                ReferenceLink::File(path) => MentionEvent::OpenFile(path),
                ReferenceLink::Skill(id) => MentionEvent::OpenSkill(id),
            })))
        },
    )?;
    let session = app.session_state.active_session_id.as_deref();
    let selected = app.chat_interaction.chat_markdown_selection.as_ref().is_some_and(|s| {
        Some(s.session_id.as_str()) == session && s.message_idx == idx && s.text_idx == usize::MAX
    });
    Some(area(content, selection, session, selected, idx, usize::MAX))
}
