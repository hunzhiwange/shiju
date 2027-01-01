use super::{Event, Tab, Workbench, files, git_busy, message, tabs};
use crate::app::components::workbench_sidebar::{
    GitProjectPickerEntry, git_project_picker_dropdown, inline_git_project_picker, matches_project,
    project_avatar_row, project_header, project_query, sidebar_note, sidebar_section,
    with_project_menu,
};
use crate::app::message::{PreviewMessage, ViewMessage, git::GitMessage};
use crate::app::{App, Message, Screen};
use desktop_assets::assets::Icon;
use desktop_editor::components::preview_panel::tabs::{move_actions, preview_tab_menu};
use desktop_editor::components::preview_panel::view::{
    content::preview_unavailable,
    editor_popovers, header_tabs,
    markdown_content::{MarkdownContent, render_preview},
};
use desktop_editor::preview::file_validation::preview_read_error_source;
use desktop_git_ui::git_panel::types::GitWorktreeOption;
use desktop_git_ui::git_panel::ui::secondary_action_button_style;
use desktop_git_ui::page;
use desktop_i18n::I18n;
use desktop_navigation::view_layout::drag::HorizontalPane;
use desktop_ui_controls::icons::icon_svg;
use desktop_ui_controls::overlays::PointBelowOverlay;
use desktop_ui_controls::right_click_area::RightClickArea;
use desktop_ui_controls::system_settings_common::{
    primary_action_btn_style, rounded_action_btn_style, settings_close_button,
    settings_divider_style, settings_modal_card, settings_muted_text_style,
    settings_optional_modal_overlay, settings_select,
};
use desktop_workspace::views::project::layout::{
    floating_files,
    work_resources::{MIN_FILE_MANAGER_WIDTH, floating_button},
};
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::text::Wrapping;
use iced::widget::{
    Space, button, column, container, mouse_area, pane_grid, responsive, row, scrollable, text,
    tooltip,
};
use iced::{Alignment, Element, Length, Padding, Theme};

const WORKSPACE_PADDING: Padding = Padding { top: 10.0, right: 4.0, bottom: 10.0, left: 4.0 };
const FILE_PREVIEW_PADDING: Padding = Padding { top: 0.0, right: 9.0, bottom: 9.0, left: 9.0 };
const FILE_DIVIDER_HIT_WIDTH: f32 = 13.0;
const DEFAULT_FILE_MANAGER_WIDTH: f32 = 270.0;

pub(crate) fn view(app: &App, tab: Tab) -> Element<'_, Message> {
    let state = &app.git_workbench;
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let base = responsive(move |size| {
        if size.width < 680.0 {
            return column![
                container(projects(app, i18n, state, tooltip::Position::Bottom)).height(154),
                workspace(app, i18n, tab),
            ]
            .spacing(2)
            .height(Length::Fill)
            .into();
        }
        let grid = pane_grid::PaneGrid::new(&state.layout, |_, main, _| {
            pane_grid::Content::new(if *main {
                workspace(app, i18n, tab)
            } else {
                projects(app, i18n, state, tooltip::Position::Right)
            })
        })
        .width(Length::Fill)
        .height(Length::Fill)
        .spacing(1.0)
        .on_resize(8.0, |event| message(Event::Resize(event)))
        .style(divider);
        container(grid).style(settings_divider_style).into()
    });
    with_project_menu(app, crate::app::project_order::ProjectList::Page(Screen::GitWorkbench), base.into())
}

fn divider(theme: &Theme) -> pane_grid::Style {
    let mut style = pane_grid::default(theme);
    style.picked_split.width = 2.0;
    style.hovered_split.width = 2.0;
    style
}

fn projects<'a>(
    app: &'a App,
    i18n: I18n,
    state: &'a Workbench,
    tooltip_position: tooltip::Position,
) -> Element<'a, Message> {
    let list = crate::app::project_order::ProjectList::Page(Screen::GitWorkbench);
    let heading = project_header(app, list,
        (!state.busy() && !state.projects_loading).then_some(message(Event::RefreshProjects)),
    );
    let query = project_query(app, list);
    let mut matches: Vec<_> = state.projects.iter().filter(|project| {
        matches_project(&query, &project.name, &project.directory)
    }).collect();
    app.project_order.sort(&mut matches, |project| &project.directory);
    let mut rows = column![].spacing(3);
    if matches.is_empty() {
        let label = if state.projects_loading {
            i18n.__("加载中")
        } else if state.projects_error.is_some() {
            i18n.__("读取项目失败")
        } else if !query.is_empty() {
            i18n.__("未找到匹配的项目")
        } else {
            i18n.__("暂无项目")
        };
        rows = rows.push(sidebar_note(label));
    }
    for project in matches {
        let id = project.id.as_str();
        let selected = state.selected.as_deref() == Some(id);
        rows = rows.push(project_avatar_row(
            app,
            list,
            project.name.clone(),
            &project.directory,
            Some(id),
            selected,
            (!state.busy()).then(|| message(Event::SelectProject(id.to_owned()))),
            tooltip_position,
        ));
    }
    if let Some(error) = &state.projects_error {
        rows = rows.push(sidebar_note(error).wrapping(Wrapping::Glyph));
    }
    sidebar_section(heading, rows)
}

fn workspace<'a>(app: &'a App, i18n: I18n, tab: Tab) -> Element<'a, Message> {
    let state = &app.git_workbench;
    let Some(project) = state.project() else {
        let label =
            if state.projects_loading { i18n.__("加载中") } else { i18n.__("请选择项目") };
        return panel(centered(label), 12);
    };
    let pane = tabs::Pane::new(app, tab);
    responsive(move |size| {
        let identity = row![
            workbench_project_picker(app, state, project),
            checkout_select(i18n, state, if size.width < 390.0 { 100.0 } else { 132.0 }),
            action(
                Icon::ArrowRepeat,
                i18n.__("刷新"),
                false,
                (!state.busy() && !state.repo_loading).then_some(Event::RefreshCheckout),
            ),
            action(
                Icon::Terminal,
                i18n.__("切换终端"),
                super::bottom_terminal_visible_for(app, Some(project.directory.as_str())),
                crate::app::project_switcher::surface_idle(app)
                    .then(|| Event::ToggleBottomTerminal(Some(project.directory.clone()))),
            ),
        ]
        .spacing(5)
        .align_y(Alignment::Center);
        let (git_actions, workspace) = if state.switching_branch {
            (None, centered(i18n.__("正在切换分支…")))
        } else if pane.show_editor {
            (None, file_preview(i18n, state, tab, &app.effective_editor_theme()))
        } else if state.repo.is_some() {
            let (actions, body) = page::workbench_view(&git_input(app), pane.git);
            (
                actions.map(|actions| actions.map(move |event| map_git(state, event))),
                crate::app::message::git::file_menu::overlay(
                    app,
                    &state.git,
                    state.source(),
                    body.map(move |event| map_git(state, event)),
                ),
            )
        } else if state.repo_loading {
            (None, centered(i18n.__("加载中")))
        } else if !state.local() {
            (None, centered(i18n.__("Git 变更管理需要本机网关")))
        } else {
            (None, centered(i18n.__("未检测到 Git 仓库")))
        };
        let mut header = row![identity.width(Length::Fill), git_actions]
            .spacing(6)
            .align_y(Alignment::Center);
        if tab != Tab::Combined {
            let icon = if app.layout_drag.file_tree_left {
                Icon::LayoutSidebar
            } else {
                Icon::LayoutSidebarReverse
            };
            let label = if pane.layout.hidden { i18n.__("显示文件面板") } else { i18n.__("隐藏文件面板") };
            header = header.push(action(icon, label, !pane.layout.hidden, Some(Event::ToggleFilePanel)));
        }
        let workspace = if pane.layout.hidden {
            workspace
        } else {
            header = header.push(floating_button(
                i18n,
                pane.layout.floating,
                Message::View(Box::new(ViewMessage::ToggleGitFilesFloating)),
            ));
            with_file_panel(app, pane, size.width, workspace)
        };
        panel(column![header, workspace].spacing(10), WORKSPACE_PADDING)
    })
    .into()
}

fn resize_file_panel(width: f32, min_width: f32, max_width: f32) -> Message {
    Message::View(Box::new(ViewMessage::HorizontalPaneDragStarted {
        pane: HorizontalPane::GitWorkbench,
        width,
        min_width,
        max_width,
    }))
}

fn with_file_panel<'a>(
    app: &'a App,
    pane: tabs::Pane<'a>,
    available: f32,
    workspace: Element<'a, Message>,
) -> Element<'a, Message> {
    let state = &app.git_workbench;
    let files = file_manager(app, pane);
    let width = pane.layout.width.unwrap_or(DEFAULT_FILE_MANAGER_WIDTH);
    if pane.layout.floating {
        let keep_open = floating_files::interacting(&state.files.interaction)
            || state.files.find.find_results_tab_menu_id.is_some();
        floating_files::view(
            workspace,
            files,
            width,
            app.layout_drag.file_tree_left,
            keep_open,
            app.layout_drag.dragging_horizontal_pane(HorizontalPane::GitWorkbench),
            resize_file_panel,
        )
    } else if available < 590.0 {
        column![
            container(workspace).height(Length::FillPortion(2)),
            container(files).height(Length::FillPortion(1)),
        ]
        .spacing(6)
        .height(Length::Fill)
        .into()
    } else {
        let available_width = available
            - WORKSPACE_PADDING.left
            - WORKSPACE_PADDING.right
            - FILE_DIVIDER_HIT_WIDTH;
        let min_width = MIN_FILE_MANAGER_WIDTH;
        let max_width = (available_width - 240.0).min(600.0);
        let width = width.clamp(min_width, max_width);
        let line =
            container(Space::new()).width(1).height(Length::Fill).style(settings_divider_style);
        let divider =
            mouse_area(container(line).center_x(Length::Fixed(FILE_DIVIDER_HIT_WIDTH)))
                .interaction(iced::mouse::Interaction::ResizingHorizontally)
                .on_press(resize_file_panel(width, min_width, max_width));
        let workspace = container(workspace).width(Length::Fill).clip(true);
        let files = container(files).width(Length::Fixed(width)).clip(true);
        let panes = if app.layout_drag.file_tree_left {
            row![files, divider, workspace]
        } else {
            row![workspace, divider, files]
        };
        panes.height(Length::Fill).into()
    }
}

#[derive(Clone, PartialEq)]
enum CheckoutOption {
    Branch(String),
    Worktree(GitWorktreeOption),
    Status(String),
}

impl std::fmt::Display for CheckoutOption {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Branch(branch) | Self::Status(branch) => f.write_str(branch),
            Self::Worktree(worktree) => f.write_str(&worktree.label),
        }
    }
}

fn workbench_project_picker<'a>(
    app: &'a App,
    state: &'a Workbench,
    current: &'a super::Project,
) -> Element<'a, Message> {
    let list = crate::app::project_order::ProjectList::GitWorkbenchPicker;
    let open = state.project_picker_open();
    let can_open = !state.busy();
    let query = project_query(app, list);
    let mut matches: Vec<_> = state
        .projects
        .iter()
        .filter(|project| matches_project(&query, &project.name, &project.directory))
        .collect();
    app.project_order.sort(&mut matches, |project| &project.directory);
    let entries = matches
        .into_iter()
        .map(|project| {
            let id = project.id.as_str();
            GitProjectPickerEntry {
                id: Some(id),
                name: project.name.clone(),
                directory: &project.directory,
                selected: state.selected.as_deref() == Some(id),
                action: (!state.busy()).then(|| message(Event::SelectProject(id.to_owned()))),
            }
        })
        .collect();
    git_project_picker_dropdown(
        app,
        list,
        current.name.clone(),
        &current.directory,
        open,
        can_open.then(|| message(Event::ProjectPickerChanged(!open))),
        message(Event::ProjectPickerChanged(false)),
        (!state.busy() && !state.projects_loading).then_some(message(Event::RefreshProjects)),
        state.projects_loading,
        state.projects_error.as_deref(),
        entries,
    )
}

pub(crate) fn inline_header_leading<'a>(
    app: &'a App,
    repo_path: Option<&str>,
) -> Element<'a, Message> {
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let project_path = app.navigation_tabs.project_path.as_deref();
    let picker = project_path.map(|path| {
        let title = desktop_workspace::basic::display_name_for_path(
            &app.workspace_state.recent_projects_meta,
            path,
        );
        inline_git_project_picker(app, title, path)
    });
    let checkout_directory =
        app.git.selected_git_worktree_directory.as_deref().or(repo_path).or(project_path);
    let busy = git_busy(&app.git);
    let modals_open = app.git.show_git_filter_help_modal || app.git.show_git_copy_modal;
    let checkout = checkout_select_control(
        i18n,
        &app.git,
        project_path,
        checkout_directory,
        busy || modals_open || repo_path.is_none(),
        128.0,
        Message::Git(Box::new(GitMessage::RefreshWorktreeOptions)),
        |branch| message(Event::SwitchInlineBranch(branch)),
        |worktree| message(Event::SelectInlineWorktree(worktree)),
    );
    let refresh = action(
        Icon::ArrowRepeat,
        i18n.__("刷新"),
        false,
        (!busy && !modals_open && repo_path.is_some()).then_some(Event::RefreshInlineCheckout),
    );
    let terminal = action(
        Icon::Terminal,
        i18n.__("切换终端"),
        super::bottom_terminal_visible_for(app, project_path),
        (!modals_open && crate::app::project_switcher::surface_idle(app))
            .then(|| Event::ToggleBottomTerminal(project_path.map(str::to_owned))),
    );
    row![picker, checkout, refresh, terminal]
        .spacing(5)
        .align_y(Alignment::Center)
        .into()
}

fn checkout_select(i18n: I18n, state: &Workbench, width: f32) -> Element<'_, Message> {
    let source = state.source();
    checkout_select_control(
        i18n,
        &state.git,
        state.project_directory(),
        state.checkout_directory(),
        state.busy() || state.repo_loading || (state.local() && state.repo.is_none()),
        width,
        source.message(GitMessage::RefreshWorktreeOptions),
        |branch| message(Event::SwitchBranch(branch)),
        move |worktree| source.message(GitMessage::SelectGitWorktree(worktree)),
    )
}

fn checkout_select_control<'a>(
    i18n: I18n,
    git: &desktop_git_ui::state::State,
    project_directory: Option<&str>,
    checkout_directory: Option<&str>,
    disabled: bool,
    width: f32,
    on_open: Message,
    on_branch: impl Fn(String) -> Message + 'a,
    on_worktree: impl Fn(GitWorktreeOption) -> Message + 'a,
) -> Element<'a, Message> {
    let worktrees = &git.git_worktree_options;
    let current_worktree =
        worktrees.iter().find(|option| Some(option.directory.as_str()) == checkout_directory);
    let current_branch = git
        .selected_branch
        .as_ref()
        .or_else(|| current_worktree.and_then(|option| option.branch.as_ref()));
    let mut options = Vec::new();
    options.extend(git.branches.iter().cloned().map(CheckoutOption::Branch));
    if worktrees.len() > 1 || options.is_empty() {
        options.extend(worktrees.iter().cloned().map(CheckoutOption::Worktree));
    }
    // The select needs an initial row to open before the gateway returns any worktrees.
    if options.is_empty() {
        let status = if git.git_worktree_options_loading || git.git_worktree_options_project_path.is_none() {
            i18n.__("加载中")
        } else {
            i18n.__("未检测到 Git 仓库")
        };
        options.push(CheckoutOption::Status(status.to_owned()));
    }
    let selected = current_worktree
        .filter(|option| {
            git.branches.is_empty()
                || current_branch.is_none()
                || Some(option.directory.as_str()) != project_directory
        })
        .cloned()
        .map(CheckoutOption::Worktree)
        .or_else(|| current_branch.cloned().map(CheckoutOption::Branch));
    let label = move |worktree: &GitWorktreeOption| {
        if Some(worktree.directory.as_str()) == project_directory {
            i18n.__("主工作区").to_owned()
        } else {
            worktree.label.split('·').next().unwrap_or(&worktree.label).trim().to_owned()
        }
    };
    let trigger = current_branch
        .cloned()
        .or_else(|| current_worktree.map(&label))
        .unwrap_or_else(|| i18n.__("当前分支").to_owned());
    settings_select(options, selected, move |option| match option {
        CheckoutOption::Branch(branch) => on_branch(branch),
        CheckoutOption::Worktree(worktree) => on_worktree(worktree),
        CheckoutOption::Status(_) => Message::None,
    })
    .format_labels(move |option| match option {
        CheckoutOption::Branch(branch) | CheckoutOption::Status(branch) => branch.clone(),
        CheckoutOption::Worktree(worktree) => {
            format!("{} · {}", i18n.__("工作树"), label(worktree))
        }
    })
    .trigger_label(trigger)
    .reload_on_open(project_directory.unwrap_or_default().to_owned(), on_open)
    .disabled(disabled || project_directory.is_none())
    .height(28.0)
    .width(width)
    .menu_min_width(250.0)
    .into()
}

fn file_manager<'a>(app: &'a App, pane: tabs::Pane<'a>) -> Element<'a, Message> {
    let state = &app.git_workbench;
    let files = &state.files;
    let interaction = &files.interaction;
    let input = desktop_file_tree::FileTreeView {
        drag_enabled: false,
        file_tree_drop_target: &None,
        file_tree_operation_in_progress: interaction.file_tree_operation_in_progress,
        file_tree_selection: &interaction.file_tree_selection,
        collapsed_project_roots: &interaction.collapsed_project_roots,
        file_tree_expanded_set: &files.expanded,
        git_changed_files: &state.git.git_changed_files,
        git_changed_files_loading: state.git.git_changed_files_loading,
        git_focused_file: pane.git.focused_file,
        file_manager_refresh_frame: files.refresh_frame,
        file_manager_changes_refreshing: files.changes_refreshing,
        file_manager_file_tree_refreshing: files.files_refreshing,
        file_manager_show_changes: !pane.show_all_files,
        file_filter: pane.filter,
        file_index: &[],
        file_tree_model: Some(files.tree_for_filter(pane.show_all_files, pane.filter)),
        desktop_locale: app.general_settings.desktop_locale,
        app_theme: &app.appearance.app_theme,
        project_path: &files.root,
        find_results_tabs: &files.find.find_results_tabs,
        active_find_results_tab_id: pane.search,
        find_results_tab_menu_id: &files.find.find_results_tab_menu_id,
        find_results_tab_menu_pos: files.find.find_results_tab_menu_pos,
        file_tree_rename_value: &interaction.file_tree_rename_value,
        file_tree_rename_path: &interaction.file_tree_rename_path,
        file_tree_create: interaction.file_tree_create.as_ref(),
        file_tree_menu_path: &interaction.file_tree_menu_path,
        file_tree_menu_source: &interaction.file_tree_menu_source,
        file_tree_menu_anchor: interaction.file_tree_menu_anchor,
        can_paste: interaction.file_tree_clipboard.is_some(),
    };
    let manager = match pane.tab {
        Tab::Combined => desktop_file_tree::view_file_manager(input),
        Tab::Changes | Tab::Files => desktop_file_tree::view_single_file_manager(input),
    };
    manager.map(move |event| match event {
        desktop_file_tree::Message::Project(event) => state.file_message(files::Event::Tree(event)),
        desktop_file_tree::Message::None => Message::None,
    })
}

fn file_preview<'a>(i18n: I18n, state: &'a Workbench, tab: Tab, theme: &Theme) -> Element<'a, Message> {
    let active = state.files.preview_for_tab(tab);
    let tabs = state.files.previews.iter().map(|tab| header_tabs::FileTab {
        key: tab.id,
        title: tab.path().and_then(|path| path.rsplit('/').next()).unwrap_or(&tab.title),
        path: &tab.title,
        selected: active.is_some_and(|file| tab.id == file.id),
        select: state.file_message(files::Event::SelectPreview(tab.id)),
        close: state.file_message(files::Event::ClosePreview(tab.id)),
    });
    let tabs = header_tabs::reorderable_file_tab_strip(
        tabs.collect(),
        state.file_picker_message(),
        i18n,
        |_| (Message::None, Message::None),
        move |&id, to| state.file_message(files::Event::MovePreview { id, to }),
        move |&id, tab, index, count| {
            let tab = RightClickArea::new(
                tab,
                Box::new(move |position| {
                    state.file_message(files::Event::ShowPreviewMenu(id, position))
                }),
            )
            .preserve_on_right_click();
            let Some((target, position)) = state.files.preview_menu else {
                return tab.into();
            };
            if id != target {
                return tab.into();
            }
            use files::{Event as FileEvent, PreviewGroup};
            let has_file = state.files.previews.iter().any(|tab| tab.id == id && tab.path().is_some());
            let file_action = |action| state.file_message(FileEvent::PreviewFileAction(id, action));
            let menu = preview_tab_menu(
                i18n,
                [
                    FileEvent::ClosePreview(id),
                    FileEvent::ClosePreviews(PreviewGroup::LeftOf(id)),
                    FileEvent::ClosePreviews(PreviewGroup::RightOf(id)),
                    FileEvent::ClosePreviews(PreviewGroup::All),
                ]
                .map(|event| state.file_message(event)),
                move_actions(index, count, |to| state.file_message(FileEvent::MovePreview { id, to })),
                has_file.then_some(&file_action),
                state.files.root.is_some(),
            );
            PointBelowOverlay::new(tab, menu)
                .show(true)
                .anchor(position)
                .on_close(state.file_message(FileEvent::DismissPreviewMenu))
                .context_menu()
                .into()
        },
    );
    let Some(file) = active else {
        return panel(
            column![tabs, centered(i18n.__("未选择文件"))].spacing(8),
            FILE_PREVIEW_PADDING,
        );
    };
    let editor = file.editor().map(|document| &document.editor.inner);
    let loaded = file.content.as_ref().and_then(|result| result.as_ref().ok());
    let markdown_mode = loaded.and_then(files::PreviewContent::markdown_preview_mode);
    let open_standalone = state.local() && file.path().is_some() && loaded.is_some();
    let tools = editor_popovers::tools(
        editor,
        editor.is_none(),
        i18n,
        state.files.editor_popover,
        markdown_mode,
        open_standalone,
    )
    .map(move |action| state.file_message(files::Event::EditorTool(file.id, action)));
    let title = row![
        text(file.title.as_str()).size(13).width(Length::Fill).wrapping(Wrapping::Glyph),
        file.location.map(|(line, column)| text(format!("{line}:{column}"))
            .size(11)
            .style(settings_muted_text_style)),
        matches!(&file.content, Some(Ok(files::PreviewContent::ReadOnly { truncated: true, .. })))
            .then(|| text(i18n.__("已截断")).size(11).style(settings_muted_text_style)),
        tools,
    ]
    .spacing(7)
    .align_y(Alignment::Center);
    let body = if let Some((source, document)) =
        loaded.and_then(files::PreviewContent::markdown_preview)
    {
        MarkdownContent::previewing(
            render_preview(
                source,
                document,
                i18n,
                theme,
                |url| Message::Preview(Box::new(PreviewMessage::DocumentLink(url))),
                crate::app::message::preview::open_markdown_path,
                (file.editor().is_some() && !state.switching_branch).then_some(move |toggle| {
                    state.file_message(files::Event::ToggleMarkdownTask(file.id, toggle))
                }),
            )
            .id(files::PREVIEW_SCROLL_ID)
            .into(),
        )
    } else {
        let source = match &file.content {
            Some(Ok(files::PreviewContent::Image(handle))) => iced::widget::image(handle.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(iced::ContentFit::Contain)
                .into(),
            Some(Ok(files::PreviewContent::Editor(document))) => {
                let id = file.id;
                let epoch = state.epoch;
                document.editor.content_view(move |event| {
                    message(Event::Files(epoch, files::Event::Editor(id, event)))
                })
            }
            Some(Ok(files::PreviewContent::ReadOnly { text: content, .. })) => {
                let font =
                    if content.is_ascii() { iced::Font::MONOSPACE } else { iced::Font::DEFAULT };
                vertical(text(content.as_str()).size(13).font(font).wrapping(Wrapping::Glyph))
            }
            Some(Err(error)) => {
                preview_unavailable(i18n.__(preview_read_error_source(error)).to_owned())
            }
            None => centered(i18n.__("加载中")),
        };
        if markdown_mode.is_some() { MarkdownContent::editing(source) } else { source }
    };
    panel(column![tabs, title, body].spacing(8), FILE_PREVIEW_PADDING)
}

fn git_input(app: &App) -> page::ViewContext<'_> {
    let state = &app.git_workbench;
    page::ViewContext {
        git: &state.git,
        app_theme: &app.appearance.app_theme,
        desktop_locale: app.general_settings.desktop_locale,
        project_path: &state.git.git_worktree_options_project_path,
        repo_path: state.repo_path(),
        context_path: state.repo_path(),
        code_mode: false,
        refresh_frame: 0,
        last_copied_code_hash: app.clipboard_state.last_copied_code_hash,
    }
}

fn map_git(state: &Workbench, event: page::Message) -> Message {
    match event {
        page::Message::Git(event) => state.source().message(event),
        page::Message::CopyCode(value) => Message::CopyCode(value),
        page::Message::ToggleSummary => message(Event::ToggleSummary),
        page::Message::AppendChat(value) => {
            Message::Chat(Box::new(crate::app::message::ChatMessage::AppendText(value)))
        }
        page::Message::OpenUrl(value) => {
            Message::View(Box::new(crate::app::message::ViewMessage::OpenUrlExternal(value)))
        }
        page::Message::OpenTerminal => message(Event::ToggleBottomTerminal(
            state.project_directory().map(str::to_owned),
        )),
        page::Message::None => Message::None,
    }
}

pub(crate) fn with_overlays<'a>(app: &'a App, root: Element<'a, Message>) -> Element<'a, Message> {
    let state = &app.git_workbench;
    let input = git_input(app);
    let root = desktop_git_ui::modal_overlays::with_git_diff_overlays(
        page::diff_comment_modal(&input).map(|modal| modal.map(move |event| map_git(state, event))),
        page::discard_file_modal(&input).map(|modal| modal.map(move |event| map_git(state, event))),
        root,
    );
    let confirm_close = state.files.closing_preview_id.and_then(|id| {
        let file = state.files.previews.iter().find(|tab| tab.id == id)?;
        let i18n = I18n::new(app.general_settings.desktop_locale);
        let cancel = state.file_message(files::Event::ConfirmClosePreview(false));
        let confirm = state.file_message(files::Event::ConfirmClosePreview(true));
        let card = settings_modal_card(
            column![
                row![
                    text(i18n.__("有未保存的修改")).size(17).width(Length::Fill),
                    settings_close_button(cancel.clone()),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                text(file.title.as_str()).wrapping(Wrapping::Glyph),
                row![
                    iced::widget::Space::new().width(Length::Fill),
                    button(text(i18n.__("取消")))
                        .padding([6, 12])
                        .style(rounded_action_btn_style)
                        .on_press(cancel.clone()),
                    button(text(i18n.__("丢弃更改")))
                        .padding([6, 12])
                        .style(primary_action_btn_style)
                        .on_press(confirm),
                ]
                .spacing(8),
            ]
            .spacing(12),
        )
        .max_width(400);
        Some((cancel, card.into()))
    });
    let root = settings_optional_modal_overlay(root, confirm_close);
    let pending_delete =
        state.files.interaction.file_tree_pending_delete.as_ref().map(|(_, paths)| paths.as_slice());
    desktop_workspace::views::modals::file_tree_delete::with_file_tree_delete_confirm(
        pending_delete,
        app.general_settings.desktop_locale,
        |event| {
            use desktop_workspace::views::modals::file_tree_delete::Event::FileTreeDeleteConfirmed;
            state.file_message(files::Event::ConfirmDelete(matches!(event, FileTreeDeleteConfirmed)))
        },
        root,
    )
}

fn panel<'a>(
    content: impl Into<Element<'a, Message>>,
    padding: impl Into<Padding>,
) -> Element<'a, Message> {
    container(content)
        .padding(padding)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|theme| container::Style {
            background: Some(theme.extended_palette().background.base.color.into()),
            ..Default::default()
        })
        .into()
}

fn centered(label: &str) -> Element<'_, Message> {
    container(text(label).size(13).style(settings_muted_text_style).wrapping(Wrapping::Glyph))
        .center(Length::Fill)
        .padding(10)
        .into()
}

fn vertical<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    scrollable(container(content).width(Length::Fill).padding(iced::Padding::ZERO.right(7)))
        .id(files::PREVIEW_SCROLL_ID)
        .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4)))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn action<'a>(
    icon: Icon,
    label: &'static str,
    active: bool,
    event: Option<Event>,
) -> Element<'a, Message> {
    tooltip(
        button(icon_svg(icon, 14.0))
            .padding([6, 7])
            .style(move |theme, status| {
                let mut style = secondary_action_button_style(theme, status);
                if active && matches!(status, button::Status::Active | button::Status::Disabled) {
                    style.background = Some(theme.palette().text.scale_alpha(0.12).into());
                }
                style
            })
            .on_press_maybe(event.map(message)),
        container(text(label).size(12)).padding(6).style(container::bordered_box),
        tooltip::Position::Bottom,
    )
    .into()
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
