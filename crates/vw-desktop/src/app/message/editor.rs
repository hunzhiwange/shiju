use crate::app::{App, Message};
use super::preview::tab::{active_document, all_documents_mut, document_slots};
use iced::Task;

pub(crate) mod metrics;
pub(crate) mod persistence;

use persistence::EditorSettingsPatch;

pub use desktop_editor::components::preview_panel::view::options::{EditorOption, EditorPopover};

pub use desktop_editor::message::editor::EditorMessage;

fn edit_active_preview(app: &mut App, event: iced_code_editor::Message) -> Task<Message> {
    if active_preview(app).is_none() {
        return Task::none();
    }
    super::preview::update(app, super::PreviewMessage::EditorEvent(event))
}

fn active_preview(app: &App) -> Option<&crate::app::PreviewTab> {
    active_document(app)
}

pub fn update(app: &mut App, message: EditorMessage) -> Task<Message> {
    let read_only = active_preview(app).is_some_and(|tab| tab.read_only || tab.truncated);
    if !desktop_editor::message::editor::prepare_message(
        app.shutdown_requested, read_only, &mut app.preview_state.editor_popover, &message,
    ) { return Task::none(); }
    match message {
        EditorMessage::Undo => edit_active_preview(app, iced_code_editor::Message::Undo),
        EditorMessage::Redo => edit_active_preview(app, iced_code_editor::Message::Redo),
        EditorMessage::Cut => edit_active_preview(app, iced_code_editor::Message::Cut),
        EditorMessage::Delete => edit_active_preview(app, iced_code_editor::Message::DeleteSelection),
        EditorMessage::Paste => {
            let Some(tab_id) = active_preview(app)
                .filter(|tab| tab.editor.markdown_preview().is_none())
                .map(|tab| tab.scroll_id.clone())
            else {
                return Task::none();
            };
            iced::clipboard::read().and_then(move |content| {
                Task::done(Message::Editor(Box::new(EditorMessage::ClipboardContentForTab(tab_id.clone(), content))))
            })
        }
        EditorMessage::ClipboardContentForTab(tab_id, content)
            if !content.is_empty()
                && super::preview::tab::visible_editor(app).is_some_and(|tab| tab.scroll_id == tab_id) =>
        {
            edit_active_preview(app, iced_code_editor::Message::Paste(content))
        }
        EditorMessage::ClipboardContentReceived(Some(content)) if !content.is_empty() => {
            edit_active_preview(app, iced_code_editor::Message::Paste(content))
        }
        EditorMessage::ClipboardContentForTab(..) | EditorMessage::ClipboardContentReceived(_) => Task::none(),

        #[cfg(not(target_arch = "wasm32"))]
        EditorMessage::CopyLspCommand(server) => {
            let state = &mut app.preview_state;
            state.copied_lsp_command = Some(server);
            state.lsp_copy_generation = state.lsp_copy_generation.wrapping_add(1);
            Task::batch([
                iced::clipboard::write(server.manual_command()),
                crate::app::message::after(
                    std::time::Duration::from_secs(2),
                    Message::Editor(Box::new(EditorMessage::ClearCopiedLspCommand(state.lsp_copy_generation))),
                ),
            ])
        }
        #[cfg(not(target_arch = "wasm32"))]
        EditorMessage::ClearCopiedLspCommand(generation) => {
            if app.preview_state.lsp_copy_generation == generation {
                app.preview_state.copied_lsp_command = None;
            }
            Task::none()
        }
        #[cfg(not(target_arch = "wasm32"))]
        EditorMessage::InstallLsp(server) => {
            if app.preview_state.installing_lsp.is_some() {
                return Task::none();
            }
            app.preview_state.installing_lsp = Some(server);
            Task::perform(crate::app::lsp::install::install(server), |result| {
                Message::Editor(Box::new(EditorMessage::LspInstalled(result)))
            })
        }
        #[cfg(not(target_arch = "wasm32"))]
        EditorMessage::LspInstalled(result) => {
            app.preview_state.installing_lsp = None;
            match result {
                Ok(()) => app.show_localized_toast(crate::app::state::ToastKind::Success,
                    "LSP 安装完成。请重启 ShiJu 后重新打开文件；若未生效，请检查 PATH。", vec![]
                ),
                Err(error) => app.show_message_toast(crate::app::state::ToastKind::Error, error),
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        EditorMessage::LspInstallationStatus(servers) => {
            if app.preview_state.installing_lsp.is_none() {
                app.preview_state.installed_lsp = servers;
            }
            Task::none()
        }
        EditorMessage::TogglePopover(kind) => {
            let resource = crate::app::resource_tabs::active_file_path(app).map(str::to_owned);
            let (tabs, active) = document_slots(&mut app.navigation_tabs, resource.as_deref());
            let editor = tabs.iter_mut()
                .find(|tab| Some(&tab.path) == active.as_ref())
                .map(|tab| {
                    tab.editor.close_markdown_preview();
                    &mut tab.editor
                });
            desktop_editor::message::editor::open_popover(
                editor, &mut app.preview_state.editor_popover, &mut app.preview_state.show_preview_context_menu,
                &mut app.preview_state.preview_nav_popup, &mut app.preview_state.show_preview_settings,
                #[cfg(not(target_arch = "wasm32"))] &mut app.preview_state.lsp_overlay,
                #[cfg(not(target_arch = "wasm32"))] &mut app.preview_state.lsp_overlay_path,
                kind,
            ).map(|event| match event {
                desktop_editor::message::editor::Event::Preview(event) =>
                    Message::Preview(Box::new(crate::app::message::PreviewMessage::EditorEvent(event))),
                desktop_editor::message::editor::Event::Message(message) => Message::Editor(Box::new(message)),
            })
        }

        EditorMessage::ToggleSettings => {
            app.preview_state.show_preview_settings = !app.preview_state.show_preview_settings;
            if app.preview_state.show_preview_settings { Task::none() } else { metrics::commit(app, None) }
        }

        EditorMessage::FontSizePreview(size) => {
            app.preview_state.editor_metrics_preview.font_size = Some(size);
            let generation = app.preview_state.editor_metrics_preview.schedule_commit();
            crate::app::message::after(
                std::time::Duration::from_millis(200),
                Message::Editor(Box::new(EditorMessage::CommitMetricsDue(generation))),
            )
        }
        EditorMessage::LineHeightPreview(height) => {
            app.preview_state.editor_metrics_preview.line_height = Some(height);
            let generation = app.preview_state.editor_metrics_preview.schedule_commit();
            crate::app::message::after(
                std::time::Duration::from_millis(200),
                Message::Editor(Box::new(EditorMessage::CommitMetricsDue(generation))),
            )
        }
        EditorMessage::CommitMetrics => metrics::commit(app, None),
        EditorMessage::CommitMetricsDue(generation) => {
            if app.preview_state.editor_metrics_preview.generation == generation {
                metrics::commit(app, None)
            } else {
                Task::none()
            }
        }
        EditorMessage::ToggleAutoLineHeight(auto) => metrics::commit(app, Some(auto)),

        EditorMessage::LanguageChanged(lang) => {
            app.preview_state.current_language = lang;

            let editors = all_documents_mut(&mut app.navigation_tabs).map(|tab| &mut tab.editor);
            #[cfg(not(target_arch = "wasm32"))]
            let editors = editors.chain(app.git_workbench.editors_mut());
            desktop_editor::message::editor::apply_language(
                editors,
                &mut app.git.git_copy_modal_code_editor, lang,
            );
            Task::none()
        }

        EditorMessage::ThemeChanged(theme) => {
            app.appearance.editor_theme = theme.clone();
            app.appearance.editor_follow_system_theme = false;

            let editors = all_documents_mut(&mut app.navigation_tabs).map(|tab| &mut tab.editor);
            #[cfg(not(target_arch = "wasm32"))]
            let editors = editors.chain(app.git_workbench.editors_mut());
            desktop_editor::message::editor::apply_theme(
                editors,
                &mut app.git.git_copy_modal_code_editor, theme.clone(),
            );

            persistence::enqueue(app, EditorSettingsPatch::theme(theme.to_string()))
        }

        EditorMessage::FileTreeLeftChanged(left) => {
            app.layout_drag.file_tree_left = left;
            persistence::enqueue(app, EditorSettingsPatch::file_tree_left(left))
        }

        EditorMessage::ToggleFollowSystemTheme(follow) => {
            app.appearance.editor_follow_system_theme = follow;

            let editor_theme = app.effective_editor_theme();

            let editors = all_documents_mut(&mut app.navigation_tabs).map(|tab| &mut tab.editor);
            #[cfg(not(target_arch = "wasm32"))]
            let editors = editors.chain(app.git_workbench.editors_mut());
            desktop_editor::message::editor::apply_theme(
                editors,
                &mut app.git.git_copy_modal_code_editor, editor_theme.clone(),
            );

            persistence::enqueue(app, EditorSettingsPatch::follow_system_theme(follow))
        }

        EditorMessage::ConfigSaved(result) => persistence::save_complete(app, result),

        message => {
            let resource = crate::app::resource_tabs::active_file_path(app).map(str::to_owned);
            let (tabs, active) = document_slots(&mut app.navigation_tabs, resource.as_deref());
            let editor = tabs.iter_mut()
                .find(|tab| Some(&tab.path) == active.as_ref())
                .map(|tab| {
                    if matches!(message, EditorMessage::OpenSearch | EditorMessage::OpenReplace) {
                        tab.editor.close_markdown_preview();
                    }
                    &mut tab.editor
                })
                .filter(|editor| editor.markdown_preview().is_none());
            desktop_editor::message::editor::update(
                editor, &mut app.preview_state.editor_popover, &mut app.preview_state.show_preview_settings, message,
            ).map(|event| match event {
                desktop_editor::message::editor::Event::Preview(event) =>
                    Message::Preview(Box::new(crate::app::message::PreviewMessage::EditorEvent(event))),
                desktop_editor::message::editor::Event::Message(message) => Message::Editor(Box::new(message)),
            })
        }
    }
}
