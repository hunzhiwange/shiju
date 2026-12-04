use super::{SEMIBOLD, activity_list, breakdown, progress, properties, scrollbar};
use crate::app::components::system_settings_common::{icon_svg, settings_close_button};
use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage;
use crate::app::views::task_board::style::{
    SCROLL_INSET, muted_icon, quiet_action, sidebar_surface,
};
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_task_board::work_views::{WorkProjectSidebarSection, WorkProjectTab, WorkProjectView};
use iced::widget::{button, column, container, row, scrollable, text};
use iced::{Alignment, Element, Length};

pub(super) fn view<'a>(
    app: &'a App,
    i18n: I18n,
    path: &'a str,
    width: f32,
    drawer: bool,
) -> Element<'a, Message> {
    use WorkProjectSidebarSection::{Activity, Breakdown, Progress, Properties};

    let Some(project) = app.task_board.work_project.as_ref() else {
        return column![].into();
    };
    let close: Message = TaskBoardMessage::ToggleWorkProjectSidebar.into();
    let view_all = (project.tab != WorkProjectTab::Activity).then(|| {
        let select = TaskBoardMessage::SelectWorkProjectTab(WorkProjectTab::Activity).into();
        let action = if drawer { Message::Batch(vec![close.clone(), select]) } else { select };
        button(text(i18n.__("查看全部")).size(12))
            .padding([5, 7])
            .style(quiet_action)
            .on_press(action)
            .into()
    });
    let sections = column![
        section(
            project,
            Properties,
            i18n.__("属性"),
            Some(settings_close_button(close).into()),
            || { properties::view(app, i18n, path, &project.properties) }
        ),
        section(project, Progress, i18n.__("进度"), None, || {
            progress::view(app, i18n, &project.progress)
        }),
        section(project, Breakdown, i18n.__("分布"), None, || {
            breakdown::view(app, i18n, project.breakdown_by_label)
        }),
        section(project, Activity, i18n.__("动态"), view_all, || {
            activity_list(app, i18n, path, true).into()
        }),
    ]
    .width(Length::Fill)
    .spacing(15);
    let content = scrollable(container(sections).padding([12.0, SCROLL_INSET]).width(Length::Fill))
        .direction(scrollable::Direction::Vertical(scrollbar()))
        .width(Length::Fill)
        .height(Length::Fill);
    container(content).width(width).height(Length::Fill).style(sidebar_surface).into()
}

fn section<'a>(
    project: &WorkProjectView,
    section: WorkProjectSidebarSection,
    title: &'a str,
    action: Option<Element<'a, Message>>,
    content: impl FnOnce() -> Element<'a, Message>,
) -> Element<'a, Message> {
    let collapsed = project.collapsed_sidebar_sections.contains(&section);
    let chevron = if collapsed { Icon::ChevronRight } else { Icon::ChevronDown };
    let disclosure = button(
        row![text(title).size(14).font(SEMIBOLD), icon_svg(chevron, 12.0).style(muted_icon)]
            .spacing(6)
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .padding([6, 7])
    .style(quiet_action)
    .on_press(TaskBoardMessage::ToggleWorkProjectSidebarSection(section).into());
    let title = row![disclosure].extend(action).spacing(4).align_y(Alignment::Center);
    let mut body = column![title].spacing(5).width(Length::Fill);
    if !collapsed {
        body = body.push(container(content()).padding([0, 7]).width(Length::Fill));
    }
    body.into()
}
