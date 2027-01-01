use desktop_chat_input::input_panel::{
    attachment, composer::ComposerAppearance, composer_icons::ComposerIcon, file_references,
    file_search, input_editor, input_menu, panel, slash_palette, slice_message::Message as Input,
    suggestions, surface_styles,
};
use desktop_chat_tools::{
    selector_input::{Message as Selection, SelectorInput},
    state::{SessionToolSelectorState, SessionToolSelectorTab},
};
use desktop_session::message::chat::{
    input::{
        clipboard::{self, ClipboardPastePayload},
        context_menus::InputContextMenuState,
        slash_palette::{
            self as slash, SlashPaletteCandidate, SlashPaletteCandidates, SlashPaletteSection,
        },
    },
    session::{compose_query_with_attachments, compose_query_with_session_context},
};
use desktop_ui_controls::overlays::AboveOverlay;
use desktop_workspace::project_message::data::FileTreeIndexSnapshot;
use iced::{
    Element, Task,
    widget::{Id, Space, column, container, operation, text_editor},
    window,
};
use vw_api_types::cli_workbench::CliWorkbenchTarget;

use super::{
    App, Message, SessionKey, Surface, Tab, Workbench,
    update::{self, Action as WorkbenchAction},
    view::View,
};
use crate::app::components::input_panel;
use crate::app::{i18n::I18n, state::ToastKind};

#[derive(Clone)]
pub(crate) enum Action {
    Input(Input),
    ToggleAttachment,
    ToggleSkills,
    CloseMenu,
    PickFiles,
    FilesPicked(Id, Vec<String>),
    RemoveFile(String),
    PreviewFile(String),
    PreviewFinished(bool),
    ReferenceFile,
    FileIndexLoaded(Id, Result<Vec<String>, String>),
    SelectSkill(Selection),
    Slash(slash_palette::Message),
    ClearSelection,
    Clipboard(Id, ClipboardPastePayload),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Menu {
    Attachment,
    Skills,
}

pub(super) struct State {
    editor_id: Id,
    draft_id: Id,
    file_results_id: Id,
    slash_results_id: Id,
    input_menu: InputContextMenuState,
    suggestions: suggestions::State,
    selector: SessionToolSelectorState,
    files: Vec<String>,
    file_index: Option<Vec<String>>,
    file_index_revision: u64,
    loading_files: bool,
    menu: Option<Menu>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            editor_id: Id::unique(),
            draft_id: Id::unique(),
            file_results_id: Id::unique(),
            slash_results_id: Id::unique(),
            input_menu: InputContextMenuState::default(),
            suggestions: suggestions::State::default(),
            selector: SessionToolSelectorState::default(),
            files: Vec::new(),
            file_index: None,
            file_index_revision: 0,
            loading_files: false,
            menu: None,
        }
    }
}

impl State {
    pub(super) fn editor_id(&self) -> Id {
        self.editor_id.clone()
    }

    pub(super) fn draft_id(&self) -> Id {
        self.draft_id.clone()
    }

    pub(super) fn message_text(&self, editor: &text_editor::Content) -> String {
        let query = compose_query_with_session_context(
            &editor.text(),
            &[],
            &self.selector.selected_manual_skills(),
            &[],
        );
        compose_query_with_attachments(&query, &self.files)
    }

    pub(super) fn clear_draft(&mut self) {
        self.files.clear();
        self.selector.clear_manual_context_selection();
        self.input_menu.close();
        self.suggestions.clear_files();
        self.suggestions.clear_slash();
        self.suggestions.file_ref_hovered_index = None;
        self.menu = None;
        self.file_index = None;
        self.file_index_revision = self.file_index_revision.wrapping_add(1);
        self.loading_files = false;
        self.draft_id = Id::unique();
    }
}

pub(super) struct Parts<'a> {
    pub(super) editor: Element<'a, Message>,
    pub(super) attachment: Option<Element<'a, Message>>,
    pub(super) skills: Option<Element<'a, Message>>,
    pub(super) attachment_strip: Option<Element<'a, Message>>,
    pub(super) file_refs: Option<Element<'a, Message>>,
    pub(super) context_card: Option<Element<'a, Message>>,
}

pub(super) fn parts<'a>(
    app: &App,
    ui: View,
    key: &SessionKey,
    tab: &'a Tab,
    placeholder: &'static str,
    editable: bool,
    appearance: &ComposerAppearance<'_>,
) -> Parts<'a> {
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let state = &tab.reply_context;
    let emit = {
        let key = key.clone();
        move |action| ui.msg(WorkbenchAction::ReplyInput(key.clone(), action))
    };
    let mut editor = if editable {
        let chrome = appearance.chrome.clone();
        let action = emit.clone();
        input_editor::build_input_editor(
            input_editor::EditorState {
                show_slash_palette: state.suggestions.show_slash_palette,
                show_file_search: state.suggestions.show_file_search,
                input_editor_id: state.editor_id(),
                i18n,
                placeholder,
                context_menu_position: state.input_menu.position,
                context_menu_open: state.input_menu.open,
            },
            &tab.reply,
            move |theme, _| surface_styles::chat_editor_style(theme, false, Some(&chrome)),
            false,
        )
        .map(move |message| action(Action::Input(message)))
    } else {
        let field = input_editor::ComposerEditor::new(&tab.reply);
        let editor = field.plain_field(appearance, false).placeholder(i18n.__(placeholder));
        field.view(editor.into())
    };

    if editable && state.suggestions.show_file_search {
        let files = state
            .suggestions
            .file_search_cache_entries
            .iter()
            .map(|item| file_search::FileSearchEntry { path: &item.path, is_dir: item.is_dir })
            .collect::<Vec<_>>();
        let action = emit.clone();
        let results = file_search::file_search_overlay(
            i18n,
            (!state.loading_files).then_some(files.as_slice()),
            &state.suggestions.file_search_query,
            Some(&tab.session.directory),
            state.suggestions.file_search_selected_index,
            state.file_results_id.clone(),
        )
        .map(move |message| action(Action::Input(message)));
        editor = AboveOverlay::new(editor, results)
            .show(true)
            .block_background_events(true)
            .flip_if_clipped()
            .gap(6.0)
            .on_close(emit(Action::Input(Input::FileSearchInputChanged(String::new()))))
            .into();
    }
    if editable && state.suggestions.show_slash_palette {
        let action = emit.clone();
        let results = slash_palette::slash_palette_overlay(
            i18n,
            &slash_sections(app, state),
            &state.suggestions.slash_palette_query,
            state.suggestions.slash_palette_selected_index,
            state.slash_results_id.clone(),
        )
        .map(move |message| action(Action::Slash(message)));
        editor = AboveOverlay::new(editor, results)
            .show(true)
            .block_background_events(true)
            .flip_if_clipped()
            .gap(6.0)
            .on_close(emit(Action::Input(Input::SlashPaletteClosed)))
            .into();
    }

    let attachment_button = editable.then(|| {
        let open = state.menu == Some(Menu::Attachment);
        let trigger = attachment::reference_trigger(i18n, open, emit(Action::ToggleAttachment));
        let menu = column![attachment::menu_row(
            i18n,
            ComposerIcon::Attachment,
            "引用项目文件",
            false,
            false,
            emit(Action::ReferenceFile),
        )];
        let menu = if can_attach(ui.surface.state(app)) {
            menu.push(attachment::menu_row(
                i18n,
                ComposerIcon::Upload,
                "本地文件",
                false,
                false,
                emit(Action::PickFiles),
            ))
        } else {
            menu
        };
        input_panel::attachment::attachment_popover(
            trigger,
            container(menu.spacing(3))
                .padding(7)
                .width(212)
                .style(surface_styles::popover_style)
                .into(),
            open,
            emit(Action::CloseMenu),
        )
    });
    let skills = editable.then(|| {
        let open = state.menu == Some(Menu::Skills);
        let button = panel::bottom_bar_round_toggle(
            ComposerIcon::Skill.svg(surface_styles::BOTTOM_BAR_ICON_SIZE).into(),
            i18n.__("技能"),
            emit(Action::ToggleSkills),
        );
        let popup = if open {
            let action = emit.clone();
            let selector = SelectorInput {
                i18n,
                show_tools: false,
                active_tab: SessionToolSelectorTab::Skills,
                tool_selector: &state.selector,
                base_tools: Vec::new(),
                mcp_tools: &[],
                selected_agent_key: "",
                main_agent_key: crate::app::state::MAIN_AGENT_KEY,
                agents: &[],
                skills: &app.skills_settings.catalog,
                skills_loading: app.skills_settings.loading,
                inventory_empty: false,
                started: true,
                acp_installed: &app.acp_settings.installed,
                acp_icons: &app.acp_settings.icons,
            };
            let picker = desktop_chat_tools::tool_selector::session_tool_selector_picker(
                selector,
                i18n.__("搜索技能"),
                false,
            )
            .map(move |selection| action(Action::SelectSkill(selection)));
            container(picker).padding(8).width(326).style(surface_styles::popover_style).into()
        } else {
            Space::new().into()
        };
        input_panel::attachment::attachment_popover(button, popup, open, emit(Action::CloseMenu))
    });
    let attachment_strip = (editable && !state.files.is_empty()).then(|| {
        let action = emit.clone();
        attachment::attachment_strip(i18n, &state.files).map(move |message| {
            action(match message {
                attachment::Message::Pick => Action::PickFiles,
                attachment::Message::Remove(path) => Action::RemoveFile(path),
                attachment::Message::PreviewImage { path, .. } => Action::PreviewFile(path),
            })
        })
    });
    let files = file_references::extract_file_mentions(&tab.reply.text());
    let file_refs = (editable && !files.is_empty()).then(|| {
        let action = emit.clone();
        file_references::render_file_references(
            i18n,
            &files,
            state.suggestions.file_ref_hovered_index,
        )
        .map(move |message| action(Action::Input(message)))
    });
    let skills_selected = state
        .selector
        .selected_manual_skills()
        .iter()
        .map(|skill| input_panel::skill_title(app, skill))
        .collect::<Vec<_>>();
    let context_card = editable
        .then(|| panel::selected_context_summary(i18n, &[], &skills_selected, &[]))
        .flatten()
        .map(|summary| {
            panel::selected_context_card(
                i18n,
                summary,
                &appearance.chrome,
                emit(Action::ToggleSkills),
                emit(Action::ClearSelection),
            )
        });
    Parts {
        editor,
        attachment: attachment_button,
        skills,
        attachment_strip,
        file_refs,
        context_card,
    }
}

fn slash_sections(app: &App, state: &State) -> Vec<SlashPaletteSection> {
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
        ..Default::default()
    };
    slash::build_ranked_slash_sections(
        &state.suggestions.slash_palette_query,
        &candidates,
        &state.suggestions.slash_palette_expanded_kinds,
    )
}

fn can_attach(state: &Workbench) -> bool {
    cfg!(not(target_arch = "wasm32"))
        && update::client(state).is_some_and(|client| client.endpoint().is_loopback())
}

pub(super) fn editable_tab<'a>(
    app: &'a App,
    surface: Surface,
    session: &str,
) -> Option<(&'a str, &'a Tab)> {
    let state = surface.state(app);
    if !surface.reply_visible(app) || state.dialog.is_some() {
        return None;
    }
    let (id, project) = state.selected_project()?;
    let tab = project.tabs.get(session)?;
    (!project.disconnected
        && project.panes.is_visible_tab(tab.view_id)
        && matches!(tab.session.target, CliWorkbenchTarget::Acp { .. })
        && tab.can_edit_reply())
    .then_some((id, tab))
}

pub(super) fn update(
    app: &mut App,
    surface: Surface,
    id: window::Id,
    key: SessionKey,
    action: Action,
) -> Task<Message> {
    if let Action::FileIndexLoaded(draft_id, result) = action {
        let Some(tab) = surface.state_mut(app).tab_mut(&key) else { return Task::none() };
        let state = &mut tab.reply_context;
        if state.draft_id != draft_id {
            return Task::none();
        }
        state.loading_files = false;
        state.file_index_revision = state.file_index_revision.wrapping_add(1);
        state.file_index = result.ok();
        if state.suggestions.show_file_search {
            let directory = &tab.session.directory;
            refresh_file_matches(state, directory);
        }
        return Task::none();
    }

    if editable_tab(app, surface, &key.session).is_none_or(|(id, _)| id != key.project) {
        return Task::none();
    }

    let needs_skills = app.skills_settings.catalog.is_empty() && !app.skills_settings.loading;
    let max_images = app.multimodal_settings.max_images as usize;
    let max_image_size_mb = app.multimodal_settings.max_image_size_mb as usize;
    let workbench = surface.state_mut(app);
    let local = can_attach(workbench);
    let preview_client = update::client(workbench);
    let generation = workbench.scope_generation;
    let Some(tab) = workbench.tab_mut(&key) else { return Task::none() };
    let editor = &mut tab.reply;
    let state = &mut tab.reply_context;
    let directory = &tab.session.directory;
    let editor_id = state.editor_id();
    let response_key = key.clone();
    let respond = move |action| {
        update::response(id, generation, WorkbenchAction::ReplyInput(response_key.clone(), action))
    };
    match action {
        Action::ToggleAttachment | Action::ToggleSkills => {
            let menu = if matches!(action, Action::ToggleAttachment) {
                Menu::Attachment
            } else {
                Menu::Skills
            };
            state.menu = (state.menu != Some(menu)).then_some(menu);
            state.selector.set_query(String::new());
            state.suggestions.clear_files();
            state.suggestions.clear_slash();
            if state.menu == Some(Menu::Skills) && needs_skills {
                return refresh_skills();
            }
        }
        Action::CloseMenu => state.menu = None,
        Action::PickFiles if local => {
            state.menu = None;
            #[cfg(not(target_arch = "wasm32"))]
            let draft_id = state.draft_id();
            #[cfg(not(target_arch = "wasm32"))]
            return Task::perform(desktop_workspace::basic::pick_attachments(), move |files| {
                respond(Action::FilesPicked(draft_id.clone(), files.unwrap_or_default()))
            });
        }
        Action::FilesPicked(draft_id, files) if local && draft_id == state.draft_id => {
            let (files, errors) =
                desktop_workspace::project_message::attachments::collect_local_attachments(
                    &state.files,
                    Some(directory),
                    max_images,
                    max_image_size_mb,
                    files,
                );
            state.files.extend(files);
            if let Some(error) = errors.into_iter().next() {
                return app.show_localized_toast(ToastKind::Error, error.source, error.arguments);
            }
        }
        Action::RemoveFile(path) => state.files.retain(|file| file != &path),
        Action::PreviewFile(path) if state.files.contains(&path) && local => {
            if let Some(client) = preview_client {
                return Task::perform(
                    async move {
                        desktop_config::config_file_manager::open_gateway_file(
                            client.endpoint(),
                            &path,
                        )
                        .await
                    },
                    move |result| respond(Action::PreviewFinished(result.is_ok())),
                );
            }
        }
        Action::PreviewFinished(false) => {
            return app.show_localized_toast(ToastKind::Error, "无法预览媒体图片", vec![]);
        }
        Action::ReferenceFile => {
            state.menu = None;
            let text = editor.text();
            let prefix =
                if text.is_empty() || text.ends_with(char::is_whitespace) { "@" } else { " @" };
            editor.perform(text_editor::Action::Move(text_editor::Motion::DocumentEnd));
            let edit = text_editor::Action::Edit(text_editor::Edit::Paste(std::sync::Arc::new(
                prefix.to_owned(),
            )));
            return Task::batch([
                update_input(app, surface, id, key, Input::InputEditorAction(edit)),
                operation::focus(editor_id),
            ]);
        }
        Action::SelectSkill(selection) => match selection {
            Selection::SessionToolSelectorSearchChanged(query) => state.selector.set_query(query),
            Selection::SessionToolSelectorSkillDirectoryScopeChanged(scope) => {
                state.selector.select_skill_directory_scope(scope)
            }
            Selection::SessionSkillSelected(skill) => state.selector.toggle_manual_skill(&skill),
            _ => {}
        },
        Action::Slash(slash_palette::Message::Expand(kind)) => {
            state.suggestions.slash_palette_expanded_kinds.insert(kind);
        }
        Action::Slash(slash_palette::Message::Select {
            kind: slash::SlashPaletteKind::Skill,
            id,
        }) => {
            state.selector.select_manual_skill(&id);
            state.suggestions.clear_slash_token(editor);
            return operation::focus(editor_id);
        }
        Action::ClearSelection => state.selector.clear_manual_context_selection(),
        Action::Clipboard(draft_id, payload) if draft_id == state.draft_id => match payload {
            ClipboardPastePayload::Text(text) => {
                let edit =
                    text_editor::Action::Edit(text_editor::Edit::Paste(std::sync::Arc::new(text)));
                return update_input(app, surface, id, key, Input::InputEditorAction(edit));
            }
            ClipboardPastePayload::AttachmentPath(path) if local => {
                return update(app, surface, id, key, Action::FilesPicked(draft_id, vec![path]));
            }
            ClipboardPastePayload::Error(label) => {
                return app.show_localized_toast(
                    ToastKind::Error,
                    "粘贴失败：%s",
                    vec![label.into()],
                );
            }
            ClipboardPastePayload::LocalizedError { source, arguments } => {
                return app.show_localized_toast(ToastKind::Error, source, arguments);
            }
            _ => {}
        },
        Action::Input(Input::SendPressed) => {
            return Task::done(Message::CliWorkbench(Box::new(super::Event::Window(
                id,
                WorkbenchAction::SendReply(key),
            ))));
        }
        Action::Input(input) => return update_input(app, surface, id, key, input),
        _ => {}
    }
    Task::none()
}

fn refresh_skills() -> Task<Message> {
    Task::done(Message::Settings(Box::new(crate::app::message::SettingsMessage::SkillsRefresh)))
}

fn update_input(
    app: &mut App,
    surface: Surface,
    id: window::Id,
    key: SessionKey,
    input: Input,
) -> Task<Message> {
    let state = surface.state(app);
    let Some(project) = state.projects.get(&key.project) else { return Task::none() };
    let Some(tab) = project.tabs.get(&key.session) else { return Task::none() };
    let sections = if matches!(
        input,
        Input::SlashPaletteNavigateUp
            | Input::SlashPaletteNavigateDown
            | Input::SlashPaletteSelectCurrent,
    ) {
        slash_sections(app, &tab.reply_context)
    } else {
        Vec::new()
    };
    let client = update::client(state);
    let project_directory = project.directory.clone();
    let generation = state.scope_generation;
    let local = can_attach(state);
    let skills_empty = app.skills_settings.catalog.is_empty();
    let skills_loading = app.skills_settings.loading;
    let Some(tab) = surface.state_mut(app).tab_mut(&key) else { return Task::none() };
    let editor = &mut tab.reply;
    let state = &mut tab.reply_context;
    let directory = &tab.session.directory;
    let response_key = key.clone();
    let respond = move |action| {
        update::response(id, generation, WorkbenchAction::ReplyInput(response_key.clone(), action))
    };
    match input {
        Input::InputEditorAction(action) => {
            let effects =
                state.suggestions.editor_action(editor, action, skills_empty, skills_loading);
            if effects.refresh_files {
                if state.file_index.is_some() {
                    refresh_file_matches(state, directory);
                } else if !state.loading_files
                    && let Some(client) = client
                {
                    state.loading_files = true;
                    let draft_id = state.draft_id();
                    let directory = directory.clone();
                    return Task::perform(
                        file_index(client, key.project, project_directory, directory),
                        move |result| respond(Action::FileIndexLoaded(draft_id.clone(), result)),
                    );
                }
            }
            if effects.refresh_skills {
                return refresh_skills();
            }
        }
        Input::FileSearchInputChanged(_) => state.suggestions.clear_files(),
        Input::FileSearchNavigateUp | Input::FileSearchNavigateDown
            if state.file_index.is_some() =>
        {
            state.suggestions.navigate_file(
                matches!(input, Input::FileSearchNavigateDown),
                state.suggestions.file_search_cache_entries.len(),
            );
        }
        Input::FileSearchSelect(_) | Input::FileSearchSelectCurrent
            if state.file_index.is_some() =>
        {
            let path = match input {
                Input::FileSearchSelect(path)
                    if state
                        .suggestions
                        .file_search_cache_entries
                        .iter()
                        .any(|entry| entry.path == path) =>
                {
                    Some(path)
                }
                Input::FileSearchSelectCurrent => state.suggestions.current_file(),
                _ => None,
            };
            if let Some(path) = path {
                state.suggestions.select_file(editor, Some(directory), &path);
                return operation::focus(state.editor_id());
            }
        }
        Input::FileReferenceHoverChanged(index) => state.suggestions.file_ref_hovered_index = index,
        Input::OpenFileReference(path) => {
            let directory = directory.clone();
            return crate::app::message::chat::input::file_search::open_reference(
                app,
                path,
                Some(&directory),
            );
        }
        Input::RemoveFileReference(path) => {
            file_references::remove_file_reference(editor, &path);
            state.suggestions.file_ref_hovered_index = None;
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
                return update(
                    app,
                    surface,
                    id,
                    key,
                    Action::Slash(slash_palette::Message::Select {
                        kind: entry.kind,
                        id: entry.id.clone(),
                    }),
                );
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
            match input_menu::update(&mut state.input_menu, editor, action).effect {
                input_menu::Effect::None => {}
                input_menu::Effect::Copy(text) => return Task::done(Message::CopyCode(text)),
                input_menu::Effect::Focus => return operation::focus(state.editor_id()),
            }
        }
        Input::PasteIntoInput => {
            state.input_menu.close();
            let draft_id = state.draft_id();
            let read = if local {
                clipboard::read_clipboard_for_input(
                    #[cfg(not(target_arch = "wasm32"))]
                    crate::app::message::project::helpers::persist_clipboard_image_attachment,
                )
            } else {
                iced::clipboard::read().map(|text| {
                    text.map_or(ClipboardPastePayload::Empty, ClipboardPastePayload::Text)
                })
            };
            return read.map(move |payload| respond(Action::Clipboard(draft_id.clone(), payload)));
        }
        _ => {}
    }
    Task::none()
}

fn refresh_file_matches(state: &mut State, directory: &str) {
    state.suggestions.refresh_file_cache(
        state.file_index.as_deref().unwrap_or_default(),
        Some(directory),
        state.file_index_revision,
    );
}

async fn file_index(
    client: vw_gateway_client::GatewayClient,
    project_id: String,
    project_directory: String,
    directory: String,
) -> Result<Vec<String>, String> {
    let checkout = desktop_workspace::project_message::gateway::resolve_checkout_file_context(
        &client,
        project_id.into(),
        &project_directory,
        &directory,
    )
    .await?;
    let files = gateway_files::GatewayFilesClient::new(client.transport().clone())
        .file_list(&vw_api_file::file::ListFilesRequest {
            project_id: checkout.project_id,
            worktree_id: checkout.worktree_id,
            path: None,
            depth: None,
        })
        .await?;
    Ok(FileTreeIndexSnapshot::from_dto(&checkout.base_directory, &files.root).files)
}

pub(super) fn collaboration_input(
    ui: View,
    token: Id,
    event: input_editor::AgentEditorEvent,
) -> Message {
    match event {
        input_editor::AgentEditorEvent::Edit(edit) => {
            ui.msg(WorkbenchAction::Collaboration(super::collaboration::Action::Edit(token, edit)))
        }
        input_editor::AgentEditorEvent::Chat(_)
        | input_editor::AgentEditorEvent::RemoveContext(_)
        | input_editor::AgentEditorEvent::OpenFile(_)
        | input_editor::AgentEditorEvent::OpenSkill(_) => Message::None,
    }
}
