use crate::DiffTheme;
use crate::message_git::messages as message;
use crate::page::help::with_settings_help_modal;
use iced::Element;
use iced::Length;
use iced::widget::column;

mod diff_view;
mod filter_options;
mod header;
mod left_panel;
mod ops;
mod repository;
pub(crate) mod repository_ops;
mod utils;
mod view_messages;

#[cfg(test)]
pub(crate) use left_panel::traverse_commit_focus;
pub use ops::{DiffFileMeta, checkout_branch, current_branch, list_branches};

pub fn diff_comment_modal<'a>(app: &ViewContext<'a>) -> Option<Element<'a, Message>> {
    diff_view::diff_comment_editor(app)
}

pub fn discard_file_modal<'a>(app: &ViewContext<'a>) -> Option<Element<'a, Message>> {
    if app.git.diff_read_only() {
        return None;
    }
    domain::discard_file_modal(app.desktop_locale, app.git.file_to_discard.as_deref()).map(
        |element| {
            element.map(|event| {
                Message::Git(match event {
                    domain::PanelMessage::CancelDiscardFile => {
                        message::GitMessage::CancelDiscardFile
                    }
                    domain::PanelMessage::DiscardFile(file) => {
                        message::GitMessage::DiscardFile(file)
                    }
                })
            })
        },
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn git_repo_path_for_app(app: &ViewContext) -> Option<String> {
    ops::git_repo_path_for_app(app)
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn git_repo_path_for_app(_app: &ViewContext) -> Option<String> {
    None
}

#[cfg(not(target_arch = "wasm32"))]
#[cfg(test)]
pub(crate) fn get_diff_file_metas_for_repo_path(path: &str) -> Vec<DiffFileMeta> {
    ops::get_diff_file_metas_for_repo_path(path)
}

#[cfg(target_arch = "wasm32")]
#[cfg(test)]
pub(crate) fn get_diff_file_metas_for_repo_path(_path: &str) -> Vec<DiffFileMeta> {
    vec![]
}

#[cfg(not(target_arch = "wasm32"))]
#[cfg(test)]
pub(crate) fn load_diff_content_for_repo_path(path: &str, meta: &DiffFileMeta) -> (String, String) {
    ops::load_diff_content_for_repo_path(path, meta)
}

#[cfg(target_arch = "wasm32")]
#[cfg(test)]
pub(crate) fn load_diff_content_for_repo_path(
    _path: &str,
    _meta: &DiffFileMeta,
) -> (String, String) {
    (String::new(), String::new())
}

pub fn changed_files_in_repo(repo_path: &str) -> Vec<String> {
    ops::get_changed_file_paths(repo_path)
}

pub fn changed_files(app: &ViewContext) -> Vec<String> {
    let Some(path) = app.project_path.as_deref() else {
        return vec![];
    };
    ops::get_changed_file_paths(path)
}

use crate::git_panel::panel as domain;
use domain::get_diff_colors;
use domain::is_dark_theme;
pub fn embedded_custom_text_diff_view<'a>(
    app: &ViewContext<'a>,
    title: String,
    file: Option<String>,
    before: String,
    after: String,
    close_message: Option<Message>,
    preview: crate::state::TextDiffPreview,
) -> Element<'a, Message> {
    let effective_theme =
        if is_dark_theme(app.app_theme) { DiffTheme::Monokai } else { DiffTheme::GitHub };
    let (
        bg_default,
        _fg_default,
        add_line_bg,
        add_word_bg,
        del_line_bg,
        del_word_bg,
        _header_bg,
        _header_fg,
    ) = get_diff_colors(effective_theme);

    diff_view::view_custom_text_diff(
        app,
        title,
        file,
        before,
        after,
        close_message,
        preview,
        effective_theme,
        bg_default,
        add_line_bg,
        add_word_bg,
        del_line_bg,
        del_word_bg,
    )
}

fn view_input<'a>(app: &ViewContext<'a>) -> domain::ViewInput<'a> {
    domain::ViewInput {
        git_diff_contents: &app.git.git_diff_contents,
        app_theme: app.app_theme,
        desktop_locale: app.desktop_locale,
        expanded_files_set: &app.git.expanded_files_set,
        git_custom_diff_after_editor: &app.git.git_custom_diff_after_editor,
        git_custom_diff_before_editor: &app.git.git_custom_diff_before_editor,
        git_custom_diff_hide_inputs: app.git.git_custom_diff_hide_inputs,
        git_custom_diff_title: &app.git.git_custom_diff_title,
        git_diff_contents_loading: &app.git.git_diff_contents_loading,
        git_diff_file_metas: &app.git.git_diff_file_metas,
        git_diff_file_metas_loading: app.git.git_diff_file_metas_loading,
        git_diff_scroll_id: &app.git.git_diff_scroll_id,
        git_filter_deleted: app.git.git_filter_deleted,
        git_filter_excluded: app.git.git_filter_excluded,
        git_filter_included: app.git.git_filter_included,
        git_filter_modified: app.git.git_filter_modified,
        git_filter_new: app.git.git_filter_new,
        git_filter_query: &app.git.git_filter_query,
        git_focused_file: &app.git.git_focused_file,
        show_git_custom_diff_modal: app.git.show_git_custom_diff_modal,
        show_git_filter_options: app.git.show_git_filter_options,
        staged_files_selected: &app.git.staged_files_selected,
        staged_hunks_selected: &app.git.staged_hunks_selected,
        staged_lines_selected: &app.git.staged_lines_selected,
        staged_old_lines_selected: &app.git.staged_old_lines_selected,
        git_diff_scroll_viewport_h: app.git.git_diff_scroll_viewport_h,
        git_diff_scroll_offset_y: app.git.git_diff_scroll_offset_y,
        diff_state: diff_view::diff_view_state(app),
        render_ctx: diff_view::diff_render_ctx(app),
        has_chat_diff: app.git.chat_text_diff.is_some(),
    }
}
pub fn view<'a>(app: &ViewContext<'a>) -> Element<'a, Message> {
    view_layout(app, None, None, std::convert::identity).1
}

pub fn view_with_project_picker<'a, E: Clone + 'static>(
    app: &ViewContext<'a>,
    picker: Element<'a, E>,
    map: fn(Message) -> E,
) -> Element<'a, E> {
    view_layout(app, Some(picker), None, map).1
}

#[derive(Clone, Copy)]
pub struct WorkbenchView<'a> {
    pub history: bool,
    pub show_summary: bool,
    pub focused_file: &'a Option<String>,
}

pub fn workbench_view<'a>(
    app: &ViewContext<'a>,
    view: WorkbenchView<'a>,
) -> (Option<Element<'a, Message>>, Element<'a, Message>) {
    view_layout(app, None, Some(view), std::convert::identity)
}

fn view_layout<'a, E: Clone + 'static>(
    app: &ViewContext<'a>,
    project_picker: Option<Element<'a, E>>,
    pane: Option<WorkbenchView<'a>>,
    map: fn(Message) -> E,
) -> (Option<Element<'a, E>>, Element<'a, E>) {
    let workbench = pane.is_some();
    let history = pane.map_or(app.git.git_repository.history, |view| view.history);
    let show_summary = pane.map_or(app.git.show_git_diff_summary, |view| view.show_summary);
    if !workbench && app.git.switching_branch {
        let label = desktop_i18n::I18n::new(app.desktop_locale).__("正在切换分支…");
        let status = iced::widget::container(
            iced::widget::text(label)
                .size(13)
                .style(desktop_ui_controls::system_settings_common::settings_muted_text_style),
        )
        .center(Length::Fill)
        .padding(10);
        let body = column![header::view(app, None, project_picker, map), status]
            .spacing(10)
            .height(Length::Fill);
        return (None, with_git_overlays(app, body.into(), map));
    }
    if history && git_repo_path_for_app(app).is_some() {
        let body = column![
            (!workbench).then(|| header::view(app, None, project_picker, map)),
            repository::toolbar(app, history).map(map),
            repository::view(app).map(map),
        ]
        .spacing(10)
        .height(Length::Fill);
        return (None, with_git_overlays(app, body.into(), map));
    }
    use domain::ViewMessage as Local;
    let mut input = view_input(app);
    if let Some(view) = pane {
        input.git_focused_file = view.focused_file;
    }
    let mut projection = domain::project_files(&input);
    if workbench
        && let Some(focused) = input.git_focused_file.as_deref()
        && let Some(index) = projection.diff_files.iter().position(|file| file.path == focused)
    {
        projection.diff_files[..=index].rotate_right(1);
    }
    let custom_diff = app.git.show_git_custom_diff_modal.then(|| {
        embedded_custom_text_diff_view(
            app,
            app.git.git_custom_diff_title.clone(),
            app.git.git_custom_diff_file.clone(),
            app.git.git_custom_diff_before_editor.text(),
            app.git.git_custom_diff_after_editor.text(),
            app.git.git_custom_diff_hide_inputs
                .then_some(Message::Git(message::GitMessage::CloseCustomDiffModal)),
            crate::state::TextDiffPreview::Panel,
        )
        .map(map)
        .map(Local::External)
    });
    let chat_diff = app.git.chat_text_diff.as_ref().map(|d| {
        embedded_custom_text_diff_view(
            app,
            d.title.clone(),
            Some(d.file.clone()),
            d.before.clone(),
            d.after.clone(),
            Some(Message::Git(message::GitMessage::CloseChatTextDiff)),
            crate::state::TextDiffPreview::Panel,
        )
        .map(map)
        .map(Local::External)
    });
    let selection = projection.selection.map(|state| {
        let paths = projection
            .diff_files
            .iter()
            .filter(|meta| !meta.submodule_needs_commit)
            .map(|meta| meta.path.clone())
            .collect();
        (state, paths)
    });
    let (actions, header) = if workbench {
        let actions = header::workbench_actions(app, selection, show_summary).map(map);
        let actions = if app.git.show_git_filter_help_modal || app.git.show_git_copy_modal {
            desktop_ui_controls::system_settings_common::settings_inactive_view(actions)
        } else {
            actions
        };
        (Some(actions), None)
    } else {
        (None, Some(header::view(app, selection, project_picker, map).map(Local::External)))
    };
    let slots = domain::ViewSlots {
        header,
        filter_options: app.git.show_git_filter_options.then(|| {
            filter_options::view(
                app,
                projection.included_count,
                projection.excluded_count,
                projection.new_count,
                projection.modified_count,
                projection.deleted_count,
            )
            .map(map)
            .map(Local::External)
        }),
        toolbar: repository::toolbar(app, history).map(map).map(Local::External),
        commit_panel: show_summary
            .then(|| left_panel::view(app).map(map).map(Local::External)),
        custom_diff,
        chat_diff,
        drag_scroll_active: workbench && app.git.git_diff_dragging,
    };
    let base = domain::view(&input, projection, slots).map(move |event| {
        let message = match event {
            Local::External(event) => return event,
            Local::Diff(event) => diff_view::map_diff_message(event),
            Local::CloseCustomDiffModal => Message::Git(message::GitMessage::CloseCustomDiffModal),
            Local::CustomDiffAfterEditorAction(value) => {
                Message::Git(message::GitMessage::CustomDiffAfterEditorAction(value))
            }
            Local::CustomDiffBeforeEditorAction(value) => {
                Message::Git(message::GitMessage::CustomDiffBeforeEditorAction(value))
            }
            Local::CustomDiffSwap => Message::Git(message::GitMessage::CustomDiffSwap),
            Local::CustomDiffTitleChanged(value) => {
                Message::Git(message::GitMessage::CustomDiffTitleChanged(value))
            }
            Local::DiffDragSelectEnd => Message::Git(message::GitMessage::DiffDragSelectEnd),
            Local::DiffScrollChanged { offset_y, viewport_h } => {
                Message::Git(message::GitMessage::DiffScrollChanged { offset_y, viewport_h })
            }
        };
        map(message)
    });
    (actions, with_git_overlays(app, base, map))
}

fn with_git_overlays<'a, E: Clone + 'static>(
    app: &ViewContext<'a>,
    base_content: Element<'a, E>,
    map: fn(Message) -> E,
) -> Element<'a, E> {
    let mut base = base_content;

    if app.git.show_git_filter_help_modal {
        base = with_settings_help_modal(
            app,
            base,
            desktop_i18n::I18n::new(app.desktop_locale).__(filter_options::FILTER_HELP_TITLE),
            filter_options::FILTER_HELP_TEXT,
            Message::Git(message::GitMessage::FilterHelpClose),
            map,
        );
    }

    if !app.git.show_git_copy_modal {
        return base;
    }
    use crate::git_panel::copy_modal::{self, CopyMessage as Local};
    let editor = app.git.git_copy_modal_use_color.then(|| {
        app.git.git_copy_modal_code_editor.view().map(move |event| {
            Local::External(map(Message::Git(message::GitMessage::CopyModalCodeEditorEvent(event))))
        })
    });
    copy_modal::copy_overlay(
        app.desktop_locale,
        app.git.git_copy_modal_use_color,
        &app.git.git_copy_modal_editor,
        editor,
        base.map(Local::External),
    )
    .map(move |event| {
        let message = match event {
            Local::External(event) => return event,
            Local::ToggleCopyModalColored(value) => {
                Message::Git(message::GitMessage::ToggleCopyModalColored(value))
            }
            Local::InsertCopyModalToChatCurrent => {
                Message::Git(message::GitMessage::InsertCopyModalToChatCurrent)
            }
            Local::CopyModalCopyCurrent => Message::Git(message::GitMessage::CopyModalCopyCurrent),
            Local::CloseCopyModal => Message::Git(message::GitMessage::CloseCopyModal),
            Local::CopyModalEditorAction(action) => {
                Message::Git(message::GitMessage::CopyModalEditorAction(action))
            }
        };
        map(message)
    })
}

mod help;
#[derive(Debug, Clone)]
pub enum Message {
    Git(crate::message_git::messages::GitMessage),
    None,
    OpenTerminal,
    ToggleSummary,
    CopyCode(String),
    AppendChat(String),
    OpenUrl(String),
}
impl desktop_chat_view::message_view::markdown_selection::SelectionMessage for Message {
    fn none() -> Self {
        Self::None
    }
    fn copy(text: String) -> Self {
        Self::CopyCode(text)
    }
    fn context(effect: desktop_ui_controls::text_editor_context_menu::TextContextEffect) -> Self {
        use desktop_ui_controls::text_editor_context_menu::TextContextEffect;
        match effect {
            TextContextEffect::Copy(text) => Self::CopyCode(text),
            TextContextEffect::Append(text) => Self::AppendChat(text),
            TextContextEffect::OpenUrl(url) => Self::OpenUrl(url),
        }
    }
    fn selection(_: String, _: usize, _: usize, _: Option<String>) -> Self {
        Self::None
    }
}
#[derive(Clone)]
pub struct ViewContext<'a> {
    pub git: &'a crate::state::State,
    pub app_theme: &'a iced::Theme,
    pub desktop_locale: config_ui::DesktopLocale,
    pub project_path: &'a Option<String>,
    pub repo_path: Option<String>,
    pub context_path: Option<String>,
    pub code_mode: bool,
    pub refresh_frame: usize,
    pub last_copied_code_hash: Option<u64>,
}

#[cfg(test)]
#[path = "repository_tests.rs"]
pub(crate) mod repository_tests;

#[cfg(test)]
#[path = "header_tests.rs"]
pub(crate) mod header_tests;

#[cfg(test)]
#[path = "left_panel_tests.rs"]
pub(crate) mod left_panel_tests;

#[cfg(test)]
#[path = "mod_tests.rs"]
pub(crate) mod mod_tests;

#[cfg(test)]
#[path = "tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
#[path = "ops_tests.rs"]
pub(crate) mod ops_tests;

mod session_changes;
pub use session_changes::{session_scroll_ids, session_view};
