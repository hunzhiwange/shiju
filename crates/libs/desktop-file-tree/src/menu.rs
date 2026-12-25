use iced::keyboard::{Key, Modifiers, key::Named};
use iced::widget::{Space, button, column, container, row, text};
use iced::{Background, Color, Element, Length, Point, Theme, Vector};
use vw_api_file::file::FileNodeKind;

use desktop_ui_controls::overlays::PointBelowOverlay;
use crate::{FileTreeAction, ProjectMessage};
use crate::{FileTreeView, Message};

struct MenuShortcut {
    action: FileTreeAction,
    key: Key<&'static str>,
    modifiers: Modifiers,
    label: &'static str,
}

impl MenuShortcut {
    const fn command(
        action: FileTreeAction,
        key: &'static str,
        mac: &'static str,
        other: &'static str,
    ) -> Self {
        Self {
            action,
            key: Key::Character(key),
            modifiers: Modifiers::COMMAND,
            label: if cfg!(target_os = "macos") { mac } else { other },
        }
    }
}

const MENU_SHORTCUTS: &[MenuShortcut] = &[
    MenuShortcut::command(FileTreeAction::Create(FileNodeKind::File), "n", "⌘N", "Ctrl+N"),
    MenuShortcut {
        action: FileTreeAction::Create(FileNodeKind::Directory),
        key: Key::Character("n"),
        modifiers: Modifiers::COMMAND.union(Modifiers::ALT),
        label: if cfg!(target_os = "macos") { "⌥⌘N" } else { "Ctrl+Alt+N" },
    },
    if cfg!(target_os = "macos") {
        MenuShortcut {
            action: FileTreeAction::Open,
            key: Key::Named(Named::ArrowDown),
            modifiers: Modifiers::COMMAND,
            label: "⌘↓",
        }
    } else {
        MenuShortcut {
            action: FileTreeAction::Open,
            key: Key::Named(Named::Enter),
            modifiers: Modifiers::NONE,
            label: "Enter",
        }
    },
    MenuShortcut::command(FileTreeAction::Cut, "x", "⌘X", "Ctrl+X"),
    MenuShortcut::command(FileTreeAction::Copy, "c", "⌘C", "Ctrl+C"),
    MenuShortcut::command(FileTreeAction::Duplicate, "d", "⌘D", "Ctrl+D"),
    MenuShortcut::command(FileTreeAction::Paste, "v", "⌘V", "Ctrl+V"),
    MenuShortcut {
        action: FileTreeAction::Rename,
        key: Key::Named(if cfg!(target_os = "macos") { Named::Enter } else { Named::F2 }),
        modifiers: Modifiers::NONE,
        label: if cfg!(target_os = "macos") { "↩" } else { "F2" },
    },
    if cfg!(target_os = "macos") {
        MenuShortcut {
            action: FileTreeAction::Delete,
            key: Key::Named(Named::Backspace),
            modifiers: Modifiers::COMMAND,
            label: "⌘⌫",
        }
    } else {
        MenuShortcut {
            action: FileTreeAction::Delete,
            key: Key::Named(Named::Delete),
            modifiers: Modifiers::NONE,
            label: "Delete",
        }
    },
];

pub fn file_tree_menu_overlay<'a>(
    app: FileTreeView<'a>,
    row: Element<'a, Message>,
    include_find_in_folder: bool,
) -> Element<'a, Message> {
    PointBelowOverlay::new(row, build_file_tree_menu(app, include_find_in_folder))
        .show(true)
        .anchor(app.file_tree_menu_anchor.unwrap_or(Point::ORIGIN))
        .on_close(Message::Project(ProjectMessage::FileTreeMenuClose))
        .on_key_press(move |key, modifiers| {
            file_tree_menu_shortcut(key, modifiers, app.can_paste).filter(|message| match message {
                Message::Project(ProjectMessage::FileTreeAction(action)) => {
                    menu_action_available(app, action)
                }
                _ => true,
            })
        })
        .capture_keyboard()
        .into()
}

fn menu_action_available(app: FileTreeView<'_>, action: &FileTreeAction) -> bool {
    action.available_in(app.file_tree_menu_source.as_deref().unwrap_or_default())
        && !(app.file_tree_operation_in_progress && matches!(action, FileTreeAction::Create(_)))
}

pub fn file_tree_menu_shortcut(
    key: &Key,
    modifiers: Modifiers,
    can_paste: bool,
) -> Option<Message> {
    let key = key.as_ref();
    let shortcut = MENU_SHORTCUTS.iter().find(|shortcut| {
        shortcut.modifiers == modifiers
            && (can_paste || shortcut.action != FileTreeAction::Paste)
            && match (&shortcut.key, &key) {
                (Key::Character(expected), Key::Character(actual)) => {
                    expected.eq_ignore_ascii_case(actual)
                }
                (expected, actual) => expected == actual,
            }
    })?;
    Some(Message::Project(ProjectMessage::FileTreeAction(shortcut.action.clone())))
}

pub fn file_tree_menu_button_style(
    theme: &Theme,
    status: iced::widget::button::Status,
) -> iced::widget::button::Style {
    let p = theme.extended_palette();
    let bg = match status {
        iced::widget::button::Status::Hovered => p.background.weak.color,
        iced::widget::button::Status::Pressed => p.background.strong.color,
        _ => Color::TRANSPARENT,
    };

    iced::widget::button::Style {
        background: Some(Background::Color(bg)),
        text_color: theme.palette().text,
        border: iced::Border { radius: 4.0.into(), ..iced::Border::default() },
        ..Default::default()
    }
}

pub fn file_tree_menu_separator_style(theme: &Theme) -> container::Style {
    let p = theme.extended_palette();
    container::Style { background: Some(p.background.strong.color.into()), ..Default::default() }
}

pub fn file_tree_menu_container_style(theme: &Theme) -> container::Style {
    let p = theme.extended_palette();
    container::Style {
        background: Some(p.background.base.color.into()),
        border: iced::Border { color: p.background.strong.color, width: 1.0, radius: 8.0.into() },
        shadow: iced::Shadow {
            color: Color::BLACK.scale_alpha(0.1),
            offset: Vector::new(0.0, 4.0),
            blur_radius: 12.0,
        },
        ..Default::default()
    }
}

fn changed_menu_file(app: FileTreeView<'_>) -> Option<String> {
    let root = app.project_path.as_deref()?;
    let path = std::path::Path::new(app.file_tree_menu_path.as_deref()?);
    let relative = path.strip_prefix(root).ok()?.to_str()?.replace('\\', "/");
    app.git_changed_files
        .iter()
        .find(|file| {
            file.trim_start_matches("./") == relative
                || (file.contains('\\') && file.replace('\\', "/").trim_start_matches("./") == relative)
        })
        .cloned()
}

pub fn build_file_tree_menu<'a>(
    app: FileTreeView<'a>,
    include_find_in_folder: bool,
) -> Element<'a, Message> {
    let menu_item = |label: &str, message: ProjectMessage| -> Element<'a, Message> {
        let label = desktop_i18n::I18n::new(app.desktop_locale).__(label).to_string();
        let mut content =
            row![text(label).size(13).width(Length::Fill)].align_y(iced::Center).spacing(12);
        if let ProjectMessage::FileTreeAction(action) = &message
            && let Some(shortcut) = MENU_SHORTCUTS.iter().find(|shortcut| &shortcut.action == action)
        {
            content = content.push(text(shortcut.label).size(12));
        }
        button(container(content).width(Length::Fill).padding([2, 8]))
            .on_press(Message::Project(message))
            .style(file_tree_menu_button_style)
            .width(Length::Fill)
            .into()
    };

    let menu_btn = |label: &str, action| menu_item(label, ProjectMessage::FileTreeAction(action));

    let separator = || -> Element<'a, Message> {
        container(Space::new())
            .width(Length::Fill)
            .height(Length::Fixed(1.0))
            .style(file_tree_menu_separator_style)
            .into()
    };

    let source = app.file_tree_menu_source.as_deref().unwrap_or_default();
    let root = source == "tree-root";
    let mut content = column![];
    if menu_action_available(app, &FileTreeAction::Create(FileNodeKind::File)) {
        content = content
            .push(menu_btn("新建文件", FileTreeAction::Create(FileNodeKind::File)))
            .push(menu_btn("新建文件夹", FileTreeAction::Create(FileNodeKind::Directory)))
            .push(separator());
    }
    if !root {
        content = content.push(menu_btn("打开", FileTreeAction::Open));
        if source == "tree-file" && let Some(path) = changed_menu_file(app) {
            content = content.push(menu_item("查看变更", ProjectMessage::OpenChangedFile(path)));
        }
        content = content.push(separator());
    }
    let content = content.push(menu_btn(
        desktop_i18n::file_manager::reveal_label(),
        FileTreeAction::RevealInFinder,
    ));
    #[cfg(not(target_arch = "wasm32"))]
    let content = content.push(menu_btn("在集成终端中打开", FileTreeAction::OpenInTerminal));
    let mut content = content.push(separator());
    if !root {
        content = content.push(menu_btn("添加到对话", FileTreeAction::AddToChat));
    }

    if include_find_in_folder {
        content = content.push(menu_btn("在文件夹中查找", FileTreeAction::FindInFolder));
    }

    if !root {
        content = content
            .push(separator())
            .push(menu_btn("剪切", FileTreeAction::Cut))
            .push(menu_btn("复制", FileTreeAction::Copy))
            .push(menu_btn("原地复制", FileTreeAction::Duplicate));
    } else if app.can_paste {
        content = content.push(separator());
    }

    if app.can_paste {
        content = content.push(menu_btn("粘贴", FileTreeAction::Paste));
    }

    content = content
        .push(separator())
        .push(menu_btn(
            if matches!(source, "tree-root" | "tree-dir" | "changes-dir") {
                "复制目录名"
            } else {
                "复制文件名"
            },
            FileTreeAction::CopyName,
        ))
        .push(menu_btn("复制上级目录", FileTreeAction::CopyParentDirectory))
        .push(menu_btn("复制路径", FileTreeAction::CopyPath))
        .push(menu_btn("复制相对路径", FileTreeAction::CopyRelativePath));
    if !root {
        content = content
            .push(separator())
            .push(menu_btn("重命名", FileTreeAction::Rename))
            .push(menu_btn("删除", FileTreeAction::Delete));
    }
    let content = content
        .width(Length::Fixed(180.0))
        .padding(2)
        .spacing(1);

    container(content).style(file_tree_menu_container_style).into()
}
