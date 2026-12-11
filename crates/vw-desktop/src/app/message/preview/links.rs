use super::{PreviewMessage, tab};
use crate::app::{App, Message, message::ViewMessage, resource_tabs, state::ToastKind};
use desktop_editor::preview::links::{resolve_document_path, resolve_project_path, split_location};
use desktop_ui_controls::selectable_text::markdown_links::LinkTarget;
use iced::Task;

pub(super) fn open(app: &mut App, url: String, project: Option<String>) -> Task<Message> {
    // 带协议的地址仍由原有的 HTTP(S) 白名单校验。
    let (path, location) = split_location(&url);
    if path.contains(':') {
        return Task::done(Message::View(ViewMessage::OpenUrlExternal(url)));
    }
    if let Some(LinkTarget::File(link)) = LinkTarget::markdown_target(path)
        && let Some(task) = open_relative(app, &link, location, project)
    {
        return task;
    }
    app.show_localized_toast(ToastKind::Error, "无法打开文件", vec![])
}

fn open_relative(
    app: &mut App,
    link: &str,
    location: Option<(usize, usize)>,
    project: Option<String>,
) -> Option<Task<Message>> {
    let cursor = location.map(|(line, column)| (line - 1, column - 1));
    if let Some(root) = project {
        let path = resolve_project_path(&root, link)?;
        return Some(tab::open_standalone(app, path, cursor, None, Some(root)));
    }
    #[cfg(not(target_arch = "wasm32"))]
    if app.navigation_tabs.screen == crate::app::Screen::GitWorkbench {
        return app.git_workbench.open_document_link(link, location);
    }

    let source = tab::active_document(app).filter(|tab| !tab.read_only)?;
    let root = source.standalone_project_root.as_deref().or_else(|| tab::current_project(app));
    let path = resolve_document_path(&source.path, root, link)?;
    if app.navigation_tabs.screen == crate::app::Screen::Preview {
        let root = source.standalone_project_root.clone();
        return Some(tab::open_standalone(app, path, cursor, None, root));
    }
    app.preview_state.pending_preview_goto = cursor.map(|(row, col)| (path.clone(), row, col));
    Some(if resource_tabs::active_file_path(app).is_some() {
        resource_tabs::open_file(app, path, None)
    } else {
        tab::update(app, PreviewMessage::Open(path))
    })
}
