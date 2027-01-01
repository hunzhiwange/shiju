use desktop_chat_input::input_panel::{
    attachment as shared, composer_icons::ComposerIcon, file_references, file_search, input_menu,
    panel, slash_palette, slice_message::Message as Input, suggestions, surface_styles,
};
use desktop_chat_input::popovers::FileMenuSection;
use desktop_chat_tools::{
    selector_input::{Message as Selection, SelectorInput},
    state::{SessionToolSelectorState, SessionToolSelectorTab},
};
use desktop_i18n::I18n;
use desktop_session::message::chat::input::{
    clipboard::ClipboardPastePayload,
    context_menus::InputContextMenuState,
    slash_palette::{
        self as slash, SlashPaletteCandidate, SlashPaletteCandidates, SlashPaletteKind,
        SlashPaletteSection,
    },
};
use desktop_ui_controls::overlays::AboveOverlay;
use gateway_interaction::{GatewayInteractionClient, SessionMcpTool, SessionMcpToolsQuery};
use iced::widget::{Id, Space, column, container, operation, text_editor};
use iced::{Element, Task};

use super::{Detail, Event, composer, message};
use crate::app::components::input_panel::attachment;
use crate::app::{App, Message};

#[derive(Clone)]
pub enum Action {
    Menu(Option<Menu>),
    Section(Option<FileMenuSection>),
    PickFiles,
    FilesPicked(Vec<String>),
    RemoveFile(String),
    PreviewFile(String),
    ReferenceFile,
    Selection(Selection),
    Slash(slash_palette::Message),
    ClearSelection,
    Clipboard(ClipboardPastePayload),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    Add,
    Tools,
    Skills,
}

pub(super) struct State {
    pub(super) editor_id: Id,
    pub(super) input_menu: InputContextMenuState,
    pub(super) selector: SessionToolSelectorState,
    pub(super) suggestions: suggestions::State,
    pub(super) files: Vec<String>,
    file_results_id: Id,
    slash_results_id: Id,
    menu: Option<Menu>,
    section: Option<FileMenuSection>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            editor_id: Id::unique(),
            input_menu: InputContextMenuState::default(),
            selector: SessionToolSelectorState::default(),
            suggestions: suggestions::State::default(),
            files: Vec::new(),
            file_results_id: Id::unique(),
            slash_results_id: Id::unique(),
            menu: None,
            section: None,
        }
    }
}

impl State {
    pub(super) fn clear_draft(&mut self) {
        self.files.clear();
        self.selector.clear_manual_context_selection();
        self.suggestions.clear_files();
        self.suggestions.clear_slash();
        self.input_menu.close();
        self.menu = None;
        self.section = None;
    }
}

fn event(id: Id, action: Action) -> Message {
    message(Event::Composer(id, composer::Action::Context(action)))
}

fn configured_tools<'a>(app: &'a App, detail: &Detail) -> &'a [String] {
    let agent = detail.summary.value.as_ref().and_then(|summary| summary.agent.as_deref());
    app.agents_settings
        .entries
        .iter()
        .find(|entry| Some(entry.key.as_str()) == agent)
        .map(|entry| entry.allowed_tools.as_slice())
        .unwrap_or_default()
}

fn mcp_tools_query(app: &App, detail: &Detail) -> Option<SessionMcpToolsQuery> {
    let summary = detail.summary.value.as_ref()?;
    Some(SessionMcpToolsQuery {
        directory: super::composer_root(app).map(str::to_owned),
        session_id: Some(detail.id.clone()),
        agent: summary.agent.as_deref().unwrap_or(crate::app::state::MAIN_AGENT_KEY).into(),
    })
}

fn mcp_tools<'a>(app: &App, detail: &'a Detail) -> &'a [SessionMcpTool] {
    detail.mcp_tools.value.as_ref()
        .filter(|(scope, _)| mcp_tools_query(app, detail).as_ref() == Some(scope))
        .map_or(&[], |(_, tools)| tools.as_slice())
}

fn refresh_mcp_tools(app: &mut App) -> Task<Message> {
    let Some(scope) = super::visible_detail(app).and_then(|detail| mcp_tools_query(app, detail))
    else {
        return Task::none();
    };
    let request = app.subagents.next_request();
    let Some(detail) = super::visible_detail_mut(app) else { return Task::none() };
    detail.mcp_tools.pending = Some(request);
    let client = crate::app::gateway_client();
    Task::perform(
        async move {
            let result = match client {
                Ok(client) => GatewayInteractionClient::new(client.transport().clone())
                    .session_mcp_tools(&scope)
                    .await,
                Err(error) => Err(error),
            };
            (scope, result)
        },
        move |(scope, result)| message(Event::McpToolsLoaded(request, scope, result)),
    )
}

pub(super) fn mcp_tools_loaded(
    app: &mut App,
    request: u64,
    scope: SessionMcpToolsQuery,
    result: Result<Vec<SessionMcpTool>, String>,
) -> Task<Message> {
    let current = super::visible_detail(app).is_some_and(|detail| {
        detail.mcp_tools.pending == Some(request)
            && mcp_tools_query(app, detail).as_ref() == Some(&scope)
    });
    if !current {
        return Task::none();
    }
    let Some(detail) = super::visible_detail_mut(app) else { return Task::none() };
    match result {
        Ok(tools) => detail.mcp_tools.finish(request, Some((scope, tools))),
        Err(error) => {
            detail.mcp_tools.finish(request, None);
            detail.mcp_tools.value = None;
            return app.show_localized_toast(
                crate::app::state::ToastKind::Error,
                "加载工具列表失败：%s",
                vec![error.into()],
            );
        }
    }
    Task::none()
}

pub(super) fn toolbar(
    app: &App,
    i18n: I18n,
    detail: &Detail,
    state: &State,
) -> Element<'static, Message> {
    let tools = configured_tools(app, detail);
    let show_tools = !tools.is_empty() || detail.summary.value.is_some();
    let add = state.menu == Some(Menu::Add);
    let close = event(detail.scroll.clone(), Action::Menu(None));
    let trigger = shared::attachment_trigger(
        i18n,
        &state.files,
        app.multimodal_settings.max_images as usize,
        app.multimodal_settings.max_image_size_mb as usize,
        surface_styles::round_icon_button_style,
        Some(add),
        event(detail.scroll.clone(), Action::Menu((!add).then_some(Menu::Add))),
    );
    let menu = if add {
        attachment::attachment_categories(
            i18n,
            state.section,
            false,
            show_tools,
            |section| event(detail.scroll.clone(), Action::Section(section)),
            |section| section_view(app, i18n, detail, state, section, tools),
            None,
        )
    } else {
        Space::new().into()
    };
    let mut controls =
        iced::widget::row![attachment::attachment_popover(trigger, menu, add, close.clone())];
    for (menu, section, icon, label) in [
        (Menu::Tools, FileMenuSection::Tools, ComposerIcon::Tools, "工具"),
        (Menu::Skills, FileMenuSection::Skills, ComposerIcon::Skill, "技能"),
    ] {
        if menu == Menu::Tools && !show_tools {
            continue;
        }
        let opened = state.menu == Some(menu);
        let trigger = panel::bottom_bar_round_toggle(
            icon.svg(surface_styles::BOTTOM_BAR_ICON_SIZE).into(),
            i18n.__(label),
            event(detail.scroll.clone(), Action::Menu((!opened).then_some(menu))),
        );
        let popup = if opened {
            section_view(app, i18n, detail, state, section, tools)
        } else {
            Space::new().into()
        };
        controls =
            controls.push(attachment::attachment_popover(trigger, popup, opened, close.clone()));
    }
    controls.spacing(4).align_y(iced::Alignment::Center).into()
}

fn section_view(
    app: &App,
    i18n: I18n,
    detail: &Detail,
    state: &State,
    section: FileMenuSection,
    tools: &[String],
) -> Element<'static, Message> {
    if section == FileMenuSection::Files {
        let mut items = column![shared::menu_row(
            i18n,
            ComposerIcon::Upload,
            "本地文件",
            false,
            false,
            event(detail.scroll.clone(), Action::PickFiles),
        )]
        .spacing(3);
        if super::composer_root(app).is_some() {
            items = items.push(shared::menu_row(
                i18n,
                ComposerIcon::Attachment,
                "引用项目文件",
                false,
                false,
                event(detail.scroll.clone(), Action::ReferenceFile),
            ));
        }
        return container(items).padding(7).width(212).style(surface_styles::popover_style).into();
    }
    let (tab, placeholder, experts) = match section {
        FileMenuSection::Experts => (SessionToolSelectorTab::Skills, "搜索专家", true),
        FileMenuSection::Skills => (SessionToolSelectorTab::Skills, "搜索技能", false),
        FileMenuSection::Tools => (SessionToolSelectorTab::Tools, "搜索工具", false),
        _ => return Space::new().into(),
    };
    let experts_only =
        experts.then(|| crate::app::components::chat_panel::tool_selector::expert_skills(app));
    let mcp = mcp_tools(app, detail);
    let input = SelectorInput {
        i18n,
        show_tools: !tools.is_empty() || tab == SessionToolSelectorTab::Tools,
        active_tab: tab,
        tool_selector: &state.selector,
        base_tools: tools
            .iter()
            .filter(|id| !config_tools::is_mcp_dynamic_tool_id(id))
            .cloned()
            .chain(mcp.iter().map(|tool| tool.id.clone()))
            .collect(),
        mcp_tools: mcp,
        selected_agent_key: "",
        main_agent_key: crate::app::state::MAIN_AGENT_KEY,
        agents: &[],
        skills: experts_only.as_deref().unwrap_or(&app.skills_settings.catalog),
        skills_loading: app.skills_settings.loading,
        inventory_empty: detail.mcp_tools.value.is_none() && !detail.mcp_tools.failed,
        started: true,
        acp_installed: &app.acp_settings.installed,
        acp_icons: &app.acp_settings.icons,
    };
    let id = detail.scroll.clone();
    let picker = desktop_chat_tools::tool_selector::session_tool_selector_picker(
        input,
        i18n.__(placeholder),
        experts,
    )
    .map(move |selection| event(id.clone(), Action::Selection(selection)));
    container(picker).padding(8).width(326).style(surface_styles::popover_style).into()
}

pub(super) fn attachment_strip(
    i18n: I18n,
    detail: &Detail,
    state: &State,
) -> Option<Element<'static, Message>> {
    let id = detail.scroll.clone();
    (!state.files.is_empty()).then(|| {
        shared::attachment_strip(i18n, &state.files).map(move |action| match action {
            shared::Message::Remove(path) => event(id.clone(), Action::RemoveFile(path)),
            shared::Message::PreviewImage { path, .. } => {
                event(id.clone(), Action::PreviewFile(path))
            }
            shared::Message::Pick => event(id.clone(), Action::PickFiles),
        })
    })
}

pub(super) fn file_references(
    i18n: I18n,
    detail: &Detail,
    draft: &composer::State,
) -> Option<Element<'static, Message>> {
    let files = file_references::extract_file_mentions(&draft.editor.text());
    let id = detail.scroll.clone();
    (!files.is_empty()).then(|| {
        file_references::render_file_references(
            i18n,
            &files,
            draft.context.suggestions.file_ref_hovered_index,
        )
        .map(move |action| message(Event::Composer(id.clone(), composer::Action::Input(action))))
    })
}

pub(super) fn selected_context(
    app: &App,
    i18n: I18n,
    detail: &Detail,
    state: &State,
    chrome: &desktop_theme::ChromeStyleOverrides,
) -> Option<Element<'static, Message>> {
    let tools = state
        .selector
        .selected_manual_tools()
        .into_iter()
        .map(|name| crate::app::i18n::other::tool_name(i18n, &name).to_owned())
        .collect::<Vec<_>>();
    let skills = state
        .selector
        .selected_manual_skills()
        .into_iter()
        .map(|name| crate::app::components::input_panel::skill_title(app, &name))
        .collect::<Vec<_>>();
    let summary = panel::selected_context_summary(i18n, &tools, &skills, &[])?;
    let menu = if skills.is_empty() { Menu::Tools } else { Menu::Skills };
    Some(panel::selected_context_card(
        i18n,
        summary,
        chrome,
        event(detail.scroll.clone(), Action::Menu(Some(menu))),
        event(detail.scroll.clone(), Action::ClearSelection),
    ))
}

pub(super) fn with_suggestions<'a>(
    app: &App,
    i18n: I18n,
    detail: &Detail,
    state: &State,
    content: Element<'a, Message>,
) -> Element<'a, Message> {
    let suggestions = &state.suggestions;
    let id = detail.scroll.clone();
    let close = message(Event::Composer(
        id.clone(),
        composer::Action::Input(Input::FileSearchInputChanged(String::new())),
    ));
    let results = if suggestions.show_file_search {
        let entries = suggestions
            .file_search_cache_entries
            .iter()
            .map(|entry| file_search::FileSearchEntry { path: &entry.path, is_dir: entry.is_dir })
            .collect::<Vec<_>>();
        file_search::file_search_overlay(
            i18n,
            Some(&entries),
            &suggestions.file_search_query,
            super::composer_root(app),
            suggestions.file_search_selected_index,
            state.file_results_id.clone(),
        )
        .map(move |action| message(Event::Composer(id.clone(), composer::Action::Input(action))))
    } else {
        Space::new().into()
    };
    let content = AboveOverlay::new(content, results)
        .show(suggestions.show_file_search)
        .flip_if_clipped()
        .gap(6.0)
        .on_close(close);

    let id = detail.scroll.clone();
    let results = if suggestions.show_slash_palette {
        slash_palette::slash_palette_overlay(
            i18n,
            &slash_sections(app, detail, state),
            &suggestions.slash_palette_query,
            suggestions.slash_palette_selected_index,
            state.slash_results_id.clone(),
        )
        .map(move |action| event(id.clone(), Action::Slash(action)))
    } else {
        Space::new().into()
    };
    AboveOverlay::new(content, results)
        .show(suggestions.show_slash_palette)
        .flip_if_clipped()
        .gap(6.0)
        .on_close(message(Event::Composer(
            detail.scroll.clone(),
            composer::Action::Input(Input::SlashPaletteClosed),
        )))
        .into()
}

fn slash_sections(app: &App, detail: &Detail, state: &State) -> Vec<SlashPaletteSection> {
    let candidates = SlashPaletteCandidates {
        skills: app
            .skills_settings
            .catalog
            .iter()
            .filter(|skill| skill.enabled && skill.installed)
            .map(|skill| SlashPaletteCandidate {
                id: skill.id.clone(),
                label: skill.title.clone(),
                description: Some(skill.description.clone()),
            })
            .collect(),
        tools: configured_tools(app, detail)
            .iter()
            .filter(|id| !config_tools::is_mcp_dynamic_tool_id(id))
            .map(|tool| SlashPaletteCandidate {
                id: tool.clone(),
                label: crate::app::state::tool_display_name(tool),
                description: None,
            })
            .chain(mcp_tools(app, detail).iter().map(|tool| SlashPaletteCandidate {
                id: tool.id.clone(),
                label: tool.display_name.clone(),
                description: Some(tool.description.clone()),
            }))
            .collect(),
        ..Default::default()
    };
    slash::build_ranked_slash_sections(
        &state.suggestions.slash_palette_query,
        &candidates,
        &state.suggestions.slash_palette_expanded_kinds,
    )
}

pub(super) fn refresh_files(app: &mut App, child: &str) {
    let root = super::composer_root(app).map(str::to_owned);
    let files = app.workspace_state.current_file_index(root.as_deref());
    let revision = app.workspace_state.file_index_revision;
    if let Some(draft) = app.subagents.composers.get_mut(child) {
        draft.context.suggestions.refresh_file_cache(files, root.as_deref(), revision);
    }
}

pub(super) fn update_input(app: &mut App, child: &str, id: Id, input: Input) -> Task<Message> {
    let root = super::composer_root(app).map(str::to_owned);
    let sections = if matches!(
        input,
        Input::SlashPaletteNavigateUp
            | Input::SlashPaletteNavigateDown
            | Input::SlashPaletteSelectCurrent
    ) {
        super::visible_detail(app)
            .zip(app.subagents.composers.get(child))
            .map(|(detail, draft)| slash_sections(app, detail, &draft.context))
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let Some(draft) = app.subagents.composers.get_mut(child).filter(|draft| !draft.is_sending())
    else {
        return Task::none();
    };
    let state = &mut draft.context;
    match input {
        Input::InputEditorAction(action) => {
            let effects = state.suggestions.editor_action(&mut draft.editor, action, false, false);
            draft.accepted = None;
            if effects.refresh_files {
                refresh_files(app, child);
            }
        }
        Input::SlashPaletteClosed => state.suggestions.clear_slash(),
        Input::SlashPaletteNavigateUp | Input::SlashPaletteNavigateDown => {
            state.suggestions.navigate_slash(
                matches!(input, Input::SlashPaletteNavigateDown),
                slash::flatten_visible_slash_entries(&sections).len(),
            );
            let (selected, total) = slash::slash_palette_scroll_row(
                &sections,
                state.suggestions.slash_palette_selected_index,
            );
            return operation::snap_to(
                state.slash_results_id.clone(),
                iced::widget::scrollable::RelativeOffset {
                    x: Some(0.0),
                    y: Some(slash::slash_palette_scroll_relative_y(selected, total)),
                },
            )
            .map(|_: ()| Message::None);
        }
        Input::SlashPaletteSelectCurrent => {
            if let Some(entry) = slash::flatten_visible_slash_entries(&sections)
                .get(state.suggestions.slash_palette_selected_index)
            {
                let select =
                    slash_palette::Message::Select { kind: entry.kind, id: entry.id.clone() };
                return update(app, child, id, Action::Slash(select));
            }
        }
        Input::FileSearchInputChanged(_) => state.suggestions.clear_files(),
        Input::FileReferenceHoverChanged(index) => state.suggestions.file_ref_hovered_index = index,
        Input::OpenFileReference(path) => {
            return crate::app::message::chat::input::file_search::open_reference(
                app,
                path,
                root.as_deref(),
            );
        }
        Input::RemoveFileReference(path) => {
            file_references::remove_file_reference(&mut draft.editor, &path);
            state.suggestions.file_ref_hovered_index = None;
            draft.accepted = None;
        }
        Input::FileSearchNavigateUp | Input::FileSearchNavigateDown => {
            state.suggestions.navigate_file(
                matches!(input, Input::FileSearchNavigateDown),
                state.suggestions.file_search_cache_entries.len(),
            )
        }
        Input::FileSearchSelect(_) | Input::FileSearchSelectCurrent => {
            let path = match input {
                Input::FileSearchSelect(path) => Some(path),
                _ => state.suggestions.current_file(),
            };
            if let Some(path) = path {
                state.suggestions.select_file(&mut draft.editor, root.as_deref(), &path);
                draft.accepted = None;
                return operation::focus(state.editor_id.clone());
            }
        }
        Input::OpenInputContextMenu { x, y } => state.input_menu.open(x, y),
        Input::CloseInputContextMenu => state.input_menu.close(),
        Input::CopyInputSelection | Input::CutInputSelection | Input::SelectAllInput => {
            let action = match input {
                Input::CopyInputSelection => input_menu::Action::Copy,
                Input::CutInputSelection => input_menu::Action::Cut,
                _ => input_menu::Action::SelectAll,
            };
            match input_menu::update(&mut state.input_menu, &mut draft.editor, action).effect {
                input_menu::Effect::None => {}
                input_menu::Effect::Copy(text) => return Task::done(Message::CopyCode(text)),
                input_menu::Effect::Focus => return operation::focus(state.editor_id.clone()),
            }
        }
        Input::PasteIntoInput => {
            state.input_menu.close();
            return desktop_session::message::chat::input::clipboard::read_clipboard_for_input(
                #[cfg(not(target_arch = "wasm32"))]
                crate::app::message::project::helpers::persist_clipboard_image_attachment,
            )
            .map(move |payload| event(id.clone(), Action::Clipboard(payload)));
        }
        _ => {}
    }
    Task::none()
}

pub(super) fn update(app: &mut App, child: &str, id: Id, action: Action) -> Task<Message> {
    use crate::app::state::ToastKind;
    let root = super::composer_root(app).map(str::to_owned);
    let Some(draft) = app.subagents.composers.get_mut(child).filter(|draft| !draft.is_sending())
    else {
        return Task::none();
    };
    let state = &mut draft.context;
    match action {
        Action::Menu(menu) => {
            state.menu = menu;
            state.section = None;
            state.selector.set_query(String::new());
            state.suggestions.clear_files();
            state.suggestions.clear_slash();
            if menu == Some(Menu::Tools) {
                return refresh_mcp_tools(app);
            }
        }
        Action::Section(section) => {
            if state.section != section {
                state.section = section;
                state.selector.set_query(String::new());
                if section == Some(FileMenuSection::Tools) {
                    return refresh_mcp_tools(app);
                }
            }
        }
        Action::PickFiles => {
            state.menu = None;
            #[cfg(not(target_arch = "wasm32"))]
            return Task::perform(desktop_workspace::basic::pick_attachments(), move |paths| {
                event(id.clone(), Action::FilesPicked(paths.unwrap_or_default()))
            });
            #[cfg(target_arch = "wasm32")]
            app.push_localized_notification("当前平台暂不支持本地附件选择", vec![]);
        }
        Action::FilesPicked(paths) => {
            let (files, errors) =
                desktop_workspace::project_message::attachments::collect_local_attachments(
                    &state.files,
                    root.as_deref(),
                    app.multimodal_settings.max_images as usize,
                    app.multimodal_settings.max_image_size_mb as usize,
                    paths,
                );
            state.files.extend(files);
            draft.accepted = None;
            if let Some(error) = errors.into_iter().next() {
                return app.show_localized_toast(ToastKind::Error, error.source, error.arguments);
            }
        }
        Action::RemoveFile(path) => {
            state.files.retain(|file| file != &path);
            draft.accepted = None;
        }
        Action::PreviewFile(path) => {
            #[cfg(not(target_arch = "wasm32"))]
            if state.files.contains(&path) {
                use crate::app::chat_image_preview::{self, Source};
                return Task::done(chat_image_preview::open(Source::SubagentDraft {
                    path,
                    composer: id,
                }));
            }
            #[cfg(target_arch = "wasm32")]
            let _ = path;
        }
        Action::ReferenceFile => {
            state.menu = None;
            let editor_id = state.editor_id.clone();
            let text = draft.editor.text();
            let prefix =
                if text.is_empty() || text.ends_with(char::is_whitespace) { "@" } else { " @" };
            draft.editor.perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
            let paste = text_editor::Action::Edit(text_editor::Edit::Paste(std::sync::Arc::new(
                prefix.to_owned(),
            )));
            return Task::batch([
                update_input(app, child, id, Input::InputEditorAction(paste)),
                operation::focus(editor_id),
            ]);
        }
        Action::Selection(selection) => match selection {
            Selection::SessionToolSelectorSearchChanged(query) => state.selector.set_query(query),
            Selection::SessionToolSelectorSkillDirectoryScopeChanged(scope) => {
                state.selector.select_skill_directory_scope(scope)
            }
            Selection::SessionToolGroupCollapsedToggled(group) => {
                state.selector.toggle_group_collapsed(group)
            }
            Selection::SessionSkillSelected(skill) => {
                state.selector.toggle_manual_skill(&skill);
                draft.accepted = None;
            }
            Selection::SessionManualToolSelected(tool) => {
                state.selector.toggle_manual_tool(&tool);
                draft.accepted = None;
            }
            _ => {}
        },
        Action::ClearSelection => state.selector.clear_manual_context_selection(),
        Action::Slash(action) => match action {
            slash_palette::Message::Expand(kind) => {
                state.suggestions.slash_palette_expanded_kinds.insert(kind);
            }
            slash_palette::Message::Select { kind, id } => {
                match kind {
                    SlashPaletteKind::Skill => state.selector.select_manual_skill(&id),
                    SlashPaletteKind::Tool => {
                        if !state.selector.is_manual_tool_selected(&id) {
                            state.selector.toggle_manual_tool(&id);
                        }
                    }
                    _ => return Task::none(),
                }
                state.suggestions.clear_slash_token(&mut draft.editor);
                draft.accepted = None;
                return operation::focus(state.editor_id.clone());
            }
        },
        Action::Clipboard(payload) => match payload {
            ClipboardPastePayload::Text(text) => {
                let edit =
                    text_editor::Action::Edit(text_editor::Edit::Paste(std::sync::Arc::new(text)));
                return update_input(app, child, id, Input::InputEditorAction(edit));
            }
            ClipboardPastePayload::AttachmentPath(path) => {
                return update(app, child, id, Action::FilesPicked(vec![path]));
            }
            ClipboardPastePayload::Empty => {}
            ClipboardPastePayload::LocalizedError { source, arguments } => {
                return app.show_localized_toast(ToastKind::Error, source, arguments);
            }
            ClipboardPastePayload::Error(error) => {
                return app.show_localized_toast(
                    ToastKind::Error,
                    "粘贴失败：%s",
                    vec![error.into()],
                );
            }
        },
    }
    Task::none()
}

#[cfg(not(target_arch = "wasm32"))]
fn voice_owned_by_child(app: &App, id: &str) -> bool {
    super::dictation_target(app, id)
        .zip(app.voice.draft.scope.as_ref())
        .is_some_and(|(target, scope)| target == scope.composer)
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn recording_child(app: &App, id: &str) -> bool {
    use crate::app::message::voice_draft::Phase;
    voice_owned_by_child(app, id)
        && matches!(app.voice.draft.phase, Phase::Recording | Phase::Transcribing)
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn voice_controls<'a>(
    app: &App,
    i18n: I18n,
    detail: &Detail,
    input: Element<'a, Message>,
    enabled: bool,
) -> (Element<'a, Message>, Option<Element<'a, Message>>) {
    use desktop_chat_input::input_panel::voice_controls as voice;
    let owned = voice_owned_by_child(app, &detail.id);
    let model = voice::Input {
        phase: if owned { app.voice.draft.phase } else { Default::default() },
        pending: owned && app.voice.draft.pending.is_some(),
        ready: owned && app.voice.ready(),
    };
    let id = detail.scroll.clone();
    let action =
        move |action| message(Event::Composer(id.clone(), composer::Action::Voice(action)));
    if recording_child(app, &detail.id) {
        return (voice::recording_bar(i18n, model, app.voice.waveform.view()).map(action), None);
    }
    use crate::app::message::voice_draft::Phase;
    let other_draft_busy = !owned
        && (app.voice.draft.pending.is_some()
            || matches!(app.voice.draft.phase, Phase::Recording | Phase::Transcribing));
    let control = (enabled && !other_draft_busy).then(|| voice::view(i18n, model).map(action));
    (input, control)
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn update_voice(
    app: &mut App,
    child: &str,
    event: desktop_chat_input::input_panel::voice_controls::Event,
) -> Task<Message> {
    use crate::app::message::voice::{self, Event as Voice};
    use desktop_chat_input::input_panel::voice_controls::Event;
    if matches!(event, Event::Start) {
        if super::visible_detail(app)
            .filter(|detail| detail.id == child)
            .and_then(|detail| detail.summary.value.as_ref())
            .is_some_and(|summary| summary.can_followup)
            && app.subagents.composers.get(child).is_some_and(|draft| draft.pending.is_none())
        {
            return voice::start_panel_dictation(app, child);
        }
        return Task::none();
    }
    if !voice_owned_by_child(app, child) {
        return Task::none();
    }
    voice::update(
        app,
        match event {
            Event::Finish => Voice::Finish,
            Event::Cancel => Voice::Cancel,
            Event::Apply => Voice::Apply,
            Event::Start => return Task::none(),
        },
    )
}
