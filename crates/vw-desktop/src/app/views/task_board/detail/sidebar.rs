use super::{discussion, event, heading, muted, property_rows as ui, quiet_action};
use crate::app::components::system_settings_common::{settings_divider, settings_toggle};
use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage;
use crate::app::{App, Message};
use desktop_assets::assets::Icon;
use desktop_task_board::detail::{Event, Field, SidebarSection};
use iced::widget::{Space, button, column, container, mouse_area, row, text};
use iced::{Alignment, Element, Length, Padding, Theme, mouse};

pub(super) fn header(app: &App, i18n: I18n) -> Element<'_, Message> {
    let state = &app.task_board.detail;
    let title = disclosure(
        i18n.__("属性"),
        state.properties_collapsed,
        None,
        Event::ToggleProperties,
    );
    let open = state.editor == Some(Field::Sidebar);
    let anchor = discussion::with_tooltip(
        button(ui::mark(Icon::Sliders))
            .padding(7)
            .style(quiet_action)
            .on_press(event(Event::EditField((!open).then_some(Field::Sidebar)))),
        i18n.__("设置属性栏"),
    );
    let anchor = if open { ui::popup(anchor, settings(app, i18n), 293.0) } else { anchor };
    row![title, anchor]
        .spacing(4)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .into()
}

pub(super) fn quick_actions<'a>(
    app: &'a App,
    i18n: I18n,
    task_id: &str,
    personal: bool,
) -> iced::widget::Column<'a, Message> {
    let collapsed = app.task_board.detail.quick_actions_collapsed;
    #[cfg(not(target_arch = "wasm32"))]
    let (count, entries) = super::super::modals::quick_actions::sidebar_entries(app, task_id);
    #[cfg(target_arch = "wasm32")]
    let (count, entries) = (None, None);
    let title = disclosure(i18n.__("快捷操作"), collapsed, count, Event::ToggleQuickActions);

    let mut section = column![title].spacing(4).width(Length::Fill);
    if !collapsed {
        let label = i18n.__(if personal { "移出我的任务" } else { "加入我的任务" });
        section = section.extend(entries).push(
            button(
                row![ui::mark(Icon::CheckSquare), text(label).size(13)]
                    .spacing(7)
                    .align_y(Alignment::Center),
            )
            .width(Length::Fill)
            .padding([6, 7])
            .style(quiet_action)
            .on_press(TaskBoardMessage::TogglePersonalTask(task_id.to_owned()).into()),
        );
    }
    section
}

pub(super) fn disclosure<'a>(
    title: &'a str,
    collapsed: bool,
    count: Option<usize>,
    action: Event,
) -> iced::widget::Button<'a, Message> {
    let chevron = if collapsed { Icon::ChevronRight } else { Icon::ChevronDown };
    let title = container(heading(title, 14)).padding(Padding::ZERO.top(2));
    let mut label = row![title, ui::mark(chevron)].spacing(6).align_y(Alignment::Center);
    if let Some(count) = count {
        label = label.push(
            container(muted(count.to_string()))
                .padding([1, 5])
                .style(super::super::style::filter_chip_surface),
        );
    }
    button(label)
        .width(Length::Fill)
        .padding([6, 7])
        .style(quiet_action)
        .on_press(event(action))
}

fn settings(app: &App, i18n: I18n) -> Element<'_, Message> {
    let board = &app.task_board;
    let preferences = &board.detail_sidebar;
    let order = preferences.sections();
    let drag = board.detail.sidebar_drag;
    let mut content = column![
        row![
            heading(i18n.__("侧栏"), 14).width(Length::Fill),
            button(text(i18n.__("恢复默认")).size(12))
                .padding([5, 7])
                .style(quiet_action)
                .on_press_maybe(
                    (*preferences != Default::default()).then(|| event(Event::ResetSidebar))
                ),
        ]
        .align_y(Alignment::Center),
        row![
            Space::new().width(22),
            text(i18n.__("属性")).size(13).width(Length::Fill),
            muted(i18n.__("始终显示")),
            settings_toggle(true),
        ]
        .spacing(5)
        .padding([4, 4])
        .align_y(Alignment::Center),
    ]
    .spacing(3);
    for (index, section) in order.iter().copied().enumerate() {
        let handle = mouse_area(container(ui::mark(Icon::ArrowsMove)).center_x(22).center_y(24))
            .interaction(mouse::Interaction::Grab)
            .on_press(event(Event::DragSidebarSection(section)));
        let up =
            move_button(Icon::ChevronUp, index.checked_sub(1).map(|index| order[index]), section);
        let down = move_button(Icon::ChevronDown, order.get(index + 1).copied(), section);
        let entry = container(
            row![
                handle,
                text(i18n.__(section.label())).size(13).width(Length::Fill),
                up,
                down,
                settings_toggle(preferences.visible(section)).on_toggle(move |visible| event(
                    Event::SetSidebarSectionVisible(section, visible)
                )),
            ]
            .spacing(3)
            .padding([3, 4])
            .align_y(Alignment::Center),
        )
        .style(move |theme: &Theme| {
            let style = container::Style::default();
            if drag == Some(section) {
                style
                    .background(theme.palette().primary.scale_alpha(0.14))
                    .border(iced::border::rounded(6))
            } else {
                style
            }
        });
        content = if drag.is_some() {
            content.push(mouse_area(entry).on_release(event(Event::DropSidebarSection(section))))
        } else {
            content.push(entry)
        };
    }
    mouse_area(
        content
            .push(settings_divider())
            .push(container(muted(i18n.__("拖动排序，设置适用于所有任务。"))).padding([5, 7])),
    )
    .on_release(event(Event::CancelSidebarDrag))
    .into()
}

fn move_button(
    icon: Icon,
    target: Option<SidebarSection>,
    section: SidebarSection,
) -> Element<'static, Message> {
    button(ui::mark(icon))
        .padding(4)
        .style(quiet_action)
        .on_press_maybe(target.map(|target| event(Event::MoveSidebarSection(section, target))))
        .into()
}
