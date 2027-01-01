#[cfg(test)]
use crate::app::Screen;
use crate::app::message::view::MenuType;
use crate::app::{App, Message, message};
use desktop_navigation::components::top_bar::menus as domain;
#[cfg(test)]
pub(crate) enum MenuEntry {
    Item {
        #[cfg(any(target_os = "macos", test))]
        action: Option<NativeMenuAction>,
        label: &'static str,
        shortcut: Option<&'static str>,
        message: Box<Message>,
    },
    Separator,
}
#[cfg(test)]
fn adapt(entry: domain::MenuEntry) -> MenuEntry {
    match entry {
        domain::MenuEntry::Separator => MenuEntry::Separator,
        domain::MenuEntry::Item { action: _action, label, shortcut, message } => MenuEntry::Item {
            #[cfg(any(target_os = "macos", test))]
            action: _action,
            label,
            shortcut,
            message: Box::new(map(*message)),
        },
    }
}
#[cfg(test)]
pub(crate) fn file_menu_entries(screen: Screen) -> Vec<MenuEntry> {
    domain::file_menu_entries(screen).into_iter().map(adapt).collect()
}
#[cfg(test)]
pub(crate) fn edit_menu_entries(is_project: bool) -> Vec<MenuEntry> {
    domain::edit_menu_entries(is_project).into_iter().map(adapt).collect()
}
#[cfg(test)]
pub(crate) fn view_menu_entries(
    workspace_mode: WorkspaceMode,
    file_manager_show_changes: bool,
) -> Vec<MenuEntry> {
    domain::view_menu_entries(workspace_mode, file_manager_show_changes)
        .into_iter()
        .map(adapt)
        .collect()
}
#[cfg(test)]
pub(crate) fn help_menu_entries() -> Vec<MenuEntry> {
    domain::help_menu_entries().into_iter().map(adapt).collect()
}
fn inputs(app: &App) -> domain::Inputs<'_> {
    domain::Inputs {
        i18n: crate::app::i18n::I18n::new(app.general_settings.desktop_locale),
        screen: app.navigation_tabs.screen,
        active_menu: app.navigation_panels.active_menu,
        workspace_mode: app.navigation_mode.workspace_mode,
        file_manager_show_changes: app.file_manager.file_manager_show_changes,
        update_version: app.desktop_update.notification_release().map(|r| r.version.as_str()),
    }
}
pub(super) fn file_menu(app: &App) -> iced::Element<'_, Message> {
    domain::file_menu_with_glass(&inputs(app), super::top_bar_glass_tokens(app)).map(map)
}
pub(super) fn edit_menu(app: &App) -> iced::Element<'_, Message> {
    domain::edit_menu_with_glass(&inputs(app), super::top_bar_glass_tokens(app)).map(map)
}
pub(super) fn view_menu(app: &App) -> iced::Element<'_, Message> {
    domain::view_menu_with_glass(&inputs(app), super::top_bar_glass_tokens(app)).map(map)
}
pub(super) fn help_menu(app: &App) -> iced::Element<'_, Message> {
    domain::help_menu_with_glass(&inputs(app), super::top_bar_glass_tokens(app)).map(map)
}
pub(crate) fn map(event: domain::Message) -> Message {
    match event {
        domain::Message::FileNewWindow => {
            Message::View(Box::new(message::ViewMessage::OpenNewWindow))
        }
        domain::Message::ProjectFileNewSession => {
            Message::View(Box::new(message::ViewMessage::ProjectFileNewSession))
        }
        domain::Message::ProjectFileNewProject => {
            Message::View(Box::new(message::ViewMessage::ProjectFileNewProject))
        }
        domain::Message::FileOpenFolder => {
            Message::Project(Box::new(message::ProjectMessage::OpenFolderPressed))
        }
        domain::Message::ProjectFileShowSessions => {
            Message::View(Box::new(message::ViewMessage::ProjectFileShowSessions))
        }
        domain::Message::ProjectFileShowProjects => {
            Message::View(Box::new(message::ViewMessage::ProjectFileShowProjects))
        }
        domain::Message::ProjectFileSaveAll => {
            Message::View(Box::new(message::ViewMessage::ProjectFileSaveAll))
        }
        domain::Message::GoHome => Message::View(Box::new(message::ViewMessage::GoHome)),
        domain::Message::WorkSidebarToggled => {
            Message::View(Box::new(message::ViewMessage::WorkSidebarToggled))
        }
        domain::Message::WorkResourceModeSelected(value) => {
            Message::View(Box::new(message::ViewMessage::WorkResourceModeSelected(value)))
        }
        domain::Message::ToggleSettingsPanel => {
            Message::View(Box::new(message::ViewMessage::ToggleSettingsPanel))
        }
        domain::Message::ToggleWorkspacePanel => {
            Message::View(Box::new(message::ViewMessage::ToggleWorkspacePanel))
        }
        domain::Message::ToggleTerminalPanel => {
            Message::View(Box::new(message::ViewMessage::ToggleTerminalPanel))
        }
        domain::Message::ToggleAboutModal => {
            Message::View(Box::new(message::ViewMessage::ToggleAboutModal))
        }
        domain::Message::RestartApp => Message::View(Box::new(message::ViewMessage::RestartApp)),
        domain::Message::InstallCliTool => {
            Message::View(Box::new(message::ViewMessage::InstallCliTool))
        }
        #[cfg(not(target_arch = "wasm32"))]
        domain::Message::InstallWeb => Message::View(Box::new(message::ViewMessage::WebInstall(
            crate::app::web_install::Event::Open,
        ))),
        domain::Message::OpenAppUpdateModal => {
            Message::View(Box::new(message::ViewMessage::OpenAppUpdateModal))
        }
        domain::Message::ToggleMenu(value) => {
            Message::View(Box::new(message::ViewMessage::ToggleMenu(value)))
        }
        domain::Message::Undo => Message::Editor(Box::new(message::editor::EditorMessage::Undo)),
        domain::Message::Redo => Message::Editor(Box::new(message::editor::EditorMessage::Redo)),
        domain::Message::OpenSearch => {
            Message::Editor(Box::new(message::editor::EditorMessage::OpenSearch))
        }
        domain::Message::OpenReplace => {
            Message::Editor(Box::new(message::editor::EditorMessage::OpenReplace))
        }
        domain::Message::FileTreeFindInProject => {
            Message::Project(Box::new(message::ProjectMessage::FileTreeFindInProject))
        }
        domain::Message::FileTreeReplaceInProject => {
            Message::Project(Box::new(message::ProjectMessage::FileTreeReplaceInProject))
        }
        domain::Message::FileManagerShowChanges(value) => {
            Message::Project(Box::new(message::ProjectMessage::FileManagerShowChanges(value)))
        }
        domain::Message::SaveFile => Message::Preview(Box::new(message::PreviewMessage::SaveFile)),
        domain::Message::CutShortcut => Message::CutShortcut,
        domain::Message::CopyShortcut => Message::CopyShortcut,
        domain::Message::PasteShortcut => Message::PasteShortcut,
        domain::Message::MenuHovered(menu) => {
            Message::View(Box::new(message::ViewMessage::MenuHovered(menu)))
        }
        domain::Message::MenuAction(event) => {
            Message::View(Box::new(message::ViewMessage::MenuAction(Box::new(map(*event)))))
        }
    }
}

#[cfg(test)]
use crate::app::components::top_bar::menu_actions::NativeMenuAction;
#[cfg(test)]
use crate::app::state::WorkspaceMode;
