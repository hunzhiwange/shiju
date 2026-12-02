//! 编辑器消息处理模块
//!
//! 本模块负责处理代码编辑器的所有交互消息，包括：
//! - 编辑器设置（字体、字号、行高、语言、主题）
//! - 搜索替换功能
//! - 剪贴板操作（复制、剪切、粘贴、删除）
//! - 撤销/重做操作
//!
//! 已提交的编辑器设置会异步保存到网关。

use crate::app::{App, Message};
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
    let path = app.navigation_tabs.active_preview_path.as_ref()?;
    app.navigation_tabs.preview_tabs.iter().find(|tab| &tab.path == path)
}

/// 处理编辑器消息并更新应用状态
///
/// 该函数是编辑器消息的核心处理器，根据不同的消息类型执行相应的操作：
/// - 更新编辑器配置（字体、字号、行高、主题等）
/// - 执行编辑操作（撤销、重做、复制、剪切、粘贴等）
/// - 管理搜索对话框状态
///
/// # 参数
///
/// * `app` - 应用状态的可变引用，包含所有编辑器相关配置
/// * `message` - 待处理的编辑器消息
///
/// # 返回值
///
/// 返回一个 `Task<Message>`，可能包含后续需要执行的异步任务：
/// - 搜索对话框操作返回编辑器事件映射任务
/// - 粘贴操作返回剪贴板读取任务
/// - 其他操作通常返回 `Task::none()`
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
            let Some(tab_id) = active_preview(app).map(|tab| tab.scroll_id.clone()) else {
                return Task::none();
            };
            iced::clipboard::read().and_then(move |content| {
                Task::done(Message::Editor(EditorMessage::ClipboardContentForTab(tab_id.clone(), content)))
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
                    Message::Editor(EditorMessage::ClearCopiedLspCommand(state.lsp_copy_generation)),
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
                Message::Editor(EditorMessage::LspInstalled(result))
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
            let editor = app.navigation_tabs.preview_tabs.iter_mut()
                .find(|tab| Some(&tab.path) == app.navigation_tabs.active_preview_path.as_ref())
                .map(|tab| &mut tab.editor);
            desktop_editor::message::editor::open_popover(
                editor, &mut app.preview_state.editor_popover, &mut app.preview_state.show_preview_context_menu,
                &mut app.preview_state.preview_nav_popup, &mut app.preview_state.show_preview_settings,
                #[cfg(not(target_arch = "wasm32"))] &mut app.preview_state.lsp_overlay,
                #[cfg(not(target_arch = "wasm32"))] &mut app.preview_state.lsp_overlay_path,
                kind,
            ).map(|event| match event {
                desktop_editor::message::editor::Event::Preview(event) =>
                    Message::Preview(crate::app::message::PreviewMessage::EditorEvent(event)),
                desktop_editor::message::editor::Event::Message(message) => Message::Editor(message),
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
                Message::Editor(EditorMessage::CommitMetricsDue(generation)),
            )
        }
        EditorMessage::LineHeightPreview(height) => {
            app.preview_state.editor_metrics_preview.line_height = Some(height);
            let generation = app.preview_state.editor_metrics_preview.schedule_commit();
            crate::app::message::after(
                std::time::Duration::from_millis(200),
                Message::Editor(EditorMessage::CommitMetricsDue(generation)),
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

        // 编辑器界面语言变更：更新所有编辑器实例的语言设置
        EditorMessage::LanguageChanged(lang) => {
            app.preview_state.current_language = lang;

            let editors = app.navigation_tabs.preview_tabs.iter_mut().map(|tab| &mut tab.editor);
            #[cfg(not(target_arch = "wasm32"))]
            let editors = editors.chain(app.git_workbench.editors_mut());
            desktop_editor::message::editor::apply_language(
                editors,
                &mut app.git.git_copy_modal_code_editor, lang,
            );
            Task::none()
        }

        // 编辑器主题变更：更新所有编辑器实例并持久化配置
        EditorMessage::ThemeChanged(theme) => {
            // 更新当前主题设置，并禁用跟随系统主题
            app.appearance.editor_theme = theme.clone();
            app.appearance.editor_follow_system_theme = false;

            let editors = app.navigation_tabs.preview_tabs.iter_mut().map(|tab| &mut tab.editor);
            #[cfg(not(target_arch = "wasm32"))]
            let editors = editors.chain(app.git_workbench.editors_mut());
            desktop_editor::message::editor::apply_theme(
                editors,
                &mut app.git.git_copy_modal_code_editor, theme.clone(),
            );

            persistence::enqueue(app, EditorSettingsPatch::theme(theme.to_string()))
        }

        // 切换是否跟随系统主题
        EditorMessage::ToggleFollowSystemTheme(follow) => {
            app.appearance.editor_follow_system_theme = follow;

            // 获取有效主题（考虑系统主题设置）
            let editor_theme = app.effective_editor_theme();

            let editors = app.navigation_tabs.preview_tabs.iter_mut().map(|tab| &mut tab.editor);
            #[cfg(not(target_arch = "wasm32"))]
            let editors = editors.chain(app.git_workbench.editors_mut());
            desktop_editor::message::editor::apply_theme(
                editors,
                &mut app.git.git_copy_modal_code_editor, editor_theme.clone(),
            );

            persistence::enqueue(app, EditorSettingsPatch::follow_system_theme(follow))
        }

        EditorMessage::ConfigSaved(result) => persistence::save_complete(app, result),

        // 撤销操作（仅限当前激活的预览标签页）
        message => {
            let editor = app.navigation_tabs.preview_tabs.iter_mut()
                .find(|tab| Some(&tab.path) == app.navigation_tabs.active_preview_path.as_ref())
                .map(|tab| &mut tab.editor);
            desktop_editor::message::editor::update(
                editor, &mut app.preview_state.editor_popover, &mut app.preview_state.show_preview_settings, message,
            ).map(|event| match event {
                desktop_editor::message::editor::Event::Preview(event) =>
                    Message::Preview(crate::app::message::PreviewMessage::EditorEvent(event)),
                desktop_editor::message::editor::Event::Message(message) => Message::Editor(message),
            })
        }
    }
}
