use crate::app::components::system_settings_common::{
    icon_svg, primary_action_btn_style, rounded_action_btn_style, settings_close_button,
    settings_divider, settings_muted_text_style, settings_panel_style,
    settings_segment_button_style, settings_text_input,
};
use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage;
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_task_board::work_views::{BuiltinWorkView, SavedWorkView, WorkToolbarMenu};
use desktop_ui_controls::{
    overlays::BelowOverlay, single_line_label::SingleLineLabel,
    system_settings_common::icons::icon_btn_svg_style,
};
use iced::widget::{Column, Row, Svg, button, column, container, row, text};
use iced::{Alignment, Element, Font, Length};

pub(in crate::app) const WORK_VIEW_NAME_INPUT_ID: &str = "task-board-work-view-name";

mod detailed;
mod options;
pub(super) use detailed::view as detailed_view;
pub(super) use options::{display_options, mode_icon};
pub(in crate::app) use options::WORK_TABLE_COLUMNS_SEARCH_ID;
pub(super) use options::header_column_picker;

fn toolbar_icon(icon: Icon, size: f32) -> Svg<'static> {
    icon_svg(icon, size).style(icon_btn_svg_style)
}

pub(super) fn view(app: &App, narrow: bool, show_sidebar: bool) -> Element<'_, Message> {
    let board = &app.task_board;
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let compact = narrow && !show_sidebar;
    let saved_view = board
        .saved_work_views
        .iter()
        .find(|view| board.selected_work_view.as_ref() == Some(&view.id));
    let display = if board.work_view == BuiltinWorkView::AllTasks && saved_view.is_none() {
        display_action(app, i18n)
    } else {
        toolbar_menu(
            board.work_toolbar_menu,
            WorkToolbarMenu::Display,
            row![
                toolbar_icon(mode_icon(board.work_display_mode()), 14.0),
                text(i18n.__("显示设置")).size(13),
            ]
            .spacing(7)
            .align_y(Alignment::Center),
            || display_options(app, i18n),
        )
    };
    let mut actions = view_controls(app, i18n).push(display);
    if !show_sidebar && !compact {
        actions = actions.push(super::work_sidebar::work_buttons(app, i18n));
    }
    let title = view_title(app, i18n, saved_view);
    let (inline_actions, separate_actions) = if compact || board.work_view_name_editing {
        (None, Some(actions))
    } else {
        (Some(actions), None)
    };
    let heading = if board.work_editor_open {
        match inline_actions {
            Some(actions) => row![container(title).width(Length::Fill), actions]
                .spacing(8)
                .align_y(Alignment::Center)
                .into(),
            None => title,
        }
    } else {
        super::work_filter_bar::with_controls(
            app,
            i18n,
            row![title].spacing(8).align_y(Alignment::Center),
            saved_view,
            inline_actions,
        )
    };
    let mut toolbar = column![heading].spacing(8);
    if compact {
        toolbar = toolbar.push(
            row![
                container(super::work_sidebar::compact_views(app, i18n)).width(Length::Fill),
                super::work_sidebar::work_buttons(app, i18n),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
    }
    if let Some(actions) = separate_actions {
        toolbar = toolbar.push(actions.wrap());
    }
    if compact
        && (cfg!(not(target_arch = "wasm32")) || !app.workspace_state.recent_projects.is_empty())
    {
        let project = super::project::selected_project_path(app).map(|path| {
            let name = desktop_workspace::basic::display_name_for_path(
                &app.workspace_state.recent_projects_meta,
                path,
            );
            (path, name)
        });
        toolbar = toolbar.push(super::project::picker(
            app,
            project.as_ref().map(|(path, name)| (*path, name.as_str())),
        ));
    }
    task_content(
        app,
        column![container(toolbar).padding([8, 18]).width(Length::Fill), settings_divider()],
    )
}

pub(super) fn project_tasks(app: &App) -> Element<'_, Message> {
    task_content(app, column![])
}

fn display_action(app: &App, i18n: I18n) -> Element<'_, Message> {
    let menu = WorkToolbarMenu::Display;
    let open = app.task_board.work_toolbar_menu == Some(menu);
    let anchor = super::style::toolbar_icon_action(
        mode_icon(app.task_board.work_display_mode()),
        i18n.__("显示设置"),
        open,
        Some(TaskBoardMessage::ShowWorkToolbarMenu((!open).then_some(menu)).into()),
    );
    if !open {
        return anchor;
    }
    toolbar_popup(anchor, display_options(app, i18n), menu)
}

pub(super) fn view_controls<'a>(app: &'a App, i18n: I18n) -> Row<'a, Message> {
    let mut actions = row![].spacing(6).align_y(Alignment::Center);
    if app.task_board.work_editor_open {
        actions = actions.push(
            button(text(i18n.__("关闭编辑")).size(13))
                .padding([6, 10])
                .style(|theme, status| settings_segment_button_style(theme, status, true))
                .on_press(TaskBoardMessage::OpenWorkViewEditor.into()),
        );
    }
    actions
}

fn task_content<'a>(app: &'a App, mut content: Column<'a, Message>) -> Element<'a, Message> {
    let board = &app.task_board;
    if board.work_project.is_none() && board.work_projects_load_failed {
        let i18n = I18n::new(app.general_settings.desktop_locale);
        content = content.push(
            button(text(i18n.__("部分项目的任务加载失败，重试")).size(12))
                .padding([5, 8])
                .style(rounded_action_btn_style)
                .on_press(TaskBoardMessage::LoadTasks.into()),
        );
    } else if board.work_project.is_none()
        && board.work_projects_request.is_some()
        && board.work_project_snapshots.is_empty()
        && !board.task_board_loading
    {
        let i18n = I18n::new(app.general_settings.desktop_locale);
        content = content.push(
            container(text(i18n.__("正在加载任务…")).size(12).style(settings_muted_text_style))
                .padding([5, 8]),
        );
    }
    if app.task_board.work_editor_open {
        content = content.push(container(super::work_view_editor::view(app)).padding([10, 14]));
    }
    content
        .push(
            container(super::board::build_work_display(app))
                .padding([8, 7])
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn view_title<'a>(
    app: &'a App,
    i18n: I18n,
    saved_view: Option<&'a SavedWorkView>,
) -> Element<'a, Message> {
    let board = &app.task_board;
    let Some(view) = saved_view else {
        return container(
            text(i18n.__(board.work_view.label()))
                .size(24)
                .font(Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT })
                .wrapping(text::Wrapping::None),
        )
        .clip(true)
        .into();
    };
    if board.work_view_name_editing {
        return view_name_editor(app, i18n, Length::Fill);
    }
    saved_view_title(app, i18n, view, false)
}

pub(super) fn view_name_editor(app: &App, i18n: I18n, input_width: Length) -> Element<'_, Message> {
    let name = &app.task_board.work_view_name;
    let can_save = !name.trim().is_empty();
    let save = Message::from(TaskBoardMessage::SaveWorkViewName);
    let input = settings_text_input(i18n.__("视图名称"), name)
        .id(WORK_VIEW_NAME_INPUT_ID)
        .width(input_width)
        .on_input(|name| TaskBoardMessage::WorkViewFieldChanged(0, name).into())
        .on_submit_maybe(can_save.then(|| save.clone()));
    row![
        toolbar_icon(Icon::ListUl, 16.0),
        container(input).max_width(340),
        button(text(i18n.__("保存")).size(13))
            .padding([6, 12])
            .style(primary_action_btn_style)
            .on_press_maybe(can_save.then_some(save)),
        settings_close_button(TaskBoardMessage::CancelWorkViewName.into()),
    ]
    .spacing(7)
    .align_y(Alignment::Center)
    .into()
}

pub(super) fn saved_view_title<'a>(
    app: &'a App,
    i18n: I18n,
    view: &SavedWorkView,
    compact: bool,
) -> Element<'a, Message> {
    let label = SingleLineLabel::new(view.name.clone(), if compact { 13.0 } else { 20.0 })
        .font(Font { weight: iced::font::Weight::Semibold, ..Font::DEFAULT })
        .shrink();
    let label: Element<'_, Message> = if compact {
        container(label).max_width(132).into()
    } else {
        label.into()
    };
    toolbar_menu(
        app.task_board.work_toolbar_menu,
        WorkToolbarMenu::ViewActions,
        row![toolbar_icon(Icon::ListUl, 16.0), label, toolbar_icon(Icon::ChevronDown, 12.0)]
            .spacing(7)
            .align_y(Alignment::Center),
        || view_menu(i18n),
    )
}

fn view_menu(i18n: I18n) -> Element<'static, Message> {
    let items = [
        (Icon::Sliders, "编辑视图", TaskBoardMessage::EditWorkView),
        (Icon::Pencil, "重命名", TaskBoardMessage::EditWorkViewName),
        (Icon::Copy, "创建副本", TaskBoardMessage::DuplicateWorkView),
    ];
    container(
        column(items.into_iter().map(|(icon, label, action)| {
            super::work_filter_picker::menu_row(icon, i18n.__(label).to_owned(), action, false)
        }))
        .spacing(3),
    )
    .width(196)
    .padding(6)
    .style(settings_panel_style)
    .into()
}

fn toolbar_menu<'a>(
    current: Option<WorkToolbarMenu>,
    menu: WorkToolbarMenu,
    label: Row<'a, Message>,
    content: impl FnOnce() -> Element<'a, Message>,
) -> Element<'a, Message> {
    let open = current == Some(menu);
    let anchor = button(label)
        .padding([6, 10])
        .style(move |theme, status| {
            if open {
                settings_segment_button_style(theme, status, true)
            } else {
                rounded_action_btn_style(theme, status)
            }
        })
        .on_press(TaskBoardMessage::ShowWorkToolbarMenu((!open).then_some(menu)).into());
    if !open {
        return anchor.into();
    }
    toolbar_popup(anchor, content(), menu)
}

fn toolbar_popup<'a>(
    anchor: impl Into<Element<'a, Message>>,
    content: Element<'a, Message>,
    menu: WorkToolbarMenu,
) -> Element<'a, Message> {
    BelowOverlay::new(anchor, content)
        .show(true)
        .align_right(menu == WorkToolbarMenu::Display)
        .within_window()
        .gap(5.0)
        .dismiss_on_escape()
        .on_close(TaskBoardMessage::ShowWorkToolbarMenu(None).into())
        .into()
}
