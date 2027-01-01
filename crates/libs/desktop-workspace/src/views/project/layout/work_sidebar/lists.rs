use super::*;
use iced::widget::column;

pub(super) fn space_tools_menu_action(
    i18n: desktop_i18n::I18n,
    label: &'static str,
    icon: Icon,
    message: Message,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    const MENU_ICON_SIZE: f32 = 15.0;
    let owned = tokens.cloned();
    button(
        row![
            container(
                navigation_icon_with_tokens(icon, tokens)
                    .width(Length::Fixed(MENU_ICON_SIZE))
                    .height(Length::Fixed(MENU_ICON_SIZE)),
            )
            .width(Length::Fixed(28.0)),
            text(i18n.__(label)).size(15),
            Space::new().width(Length::Fill),
        ]
        .spacing(10)
        .align_y(iced::Alignment::Center)
        .width(Length::Fill),
    )
    .on_press(Message::Batch(vec![
        Message::Project(ProjectMessage::ProjectToolsMenuClosed),
        message,
    ]))
    .padding([11, 12])
    .width(Length::Fill)
    .style(move |theme, status| {
        if let Some(tokens) = owned.as_ref() {
            navigation_button_style_with_tokens(tokens, status)
        } else {
            navigation_button_style(theme, status)
        }
    })
    .into()
}

pub(super) fn space_tools_menu_dynamic_action(
    label: String,
    icon: Icon,
    message: Message,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    const MENU_ICON_SIZE: f32 = 15.0;
    let owned = tokens.cloned();
    button(
        row![
            container(
                navigation_icon_with_tokens(icon, tokens)
                    .width(Length::Fixed(MENU_ICON_SIZE))
                    .height(Length::Fixed(MENU_ICON_SIZE)),
            )
            .width(Length::Fixed(28.0)),
            text(label).size(15),
            Space::new().width(Length::Fill),
        ]
        .spacing(10)
        .align_y(iced::Alignment::Center)
        .width(Length::Fill),
    )
    .on_press(Message::Batch(vec![
        Message::Project(ProjectMessage::ProjectToolsMenuClosed),
        message,
    ]))
    .padding([11, 12])
    .width(Length::Fill)
    .style(move |theme, status| {
        if let Some(tokens) = owned.as_ref() {
            navigation_button_style_with_tokens(tokens, status)
        } else {
            navigation_button_style(theme, status)
        }
    })
    .into()
}

pub(super) fn space_tools_menu(
    i18n: desktop_i18n::I18n,
    path: String,
    custom_sections: &CustomSectionsCatalog,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let current_section = custom_sections.section_id_for_project(&path);
    let mut section_actions = column![space_tools_menu_action(
        i18n,
        "新建分区…",
        Icon::Plus,
        Message::View(ViewMessage::CreateCustomSectionForProject(path.clone())),
        tokens,
    )]
    .spacing(3);
    if !custom_sections.sections.is_empty() {
        let mut choices = column![].spacing(3);
        for sec in &custom_sections.sections {
            let is_current = current_section == Some(sec.id.as_str());
            let (label, icon) = if is_current {
                (sec.name.clone(), Icon::Check)
            } else {
                (
                    i18n.format("移至「%s」", &[sec.name.as_str().into()])
                        .unwrap_or_else(|_| sec.name.clone()),
                    Icon::FolderOpen,
                )
            };
            let next = (!is_current).then(|| sec.id.clone());
            choices = choices.push(space_tools_menu_dynamic_action(
                label,
                icon,
                Message::View(ViewMessage::AssignProjectCustomSection(path.clone(), next)),
                tokens,
            ));
        }
        let choices_el: Element<'static, Message> = if custom_sections.sections.len() > 4 {
            container(
                scrollable(container(choices).padding([0, 4]).width(Length::Fill))
                    .direction(Direction::Vertical(
                        Scrollbar::new()
                            .width(WORK_SIDEBAR_SCROLLBAR_WIDTH)
                            .scroller_width(WORK_SIDEBAR_SCROLLBAR_WIDTH),
                    ))
                    .width(Length::Fill),
            )
            .max_height(176.0)
            .into()
        } else {
            choices.into()
        };
        section_actions = section_actions.push(choices_el);
    }
    if current_section.is_some() {
        section_actions = section_actions.push(space_tools_menu_action(
            i18n,
            "移出分区",
            Icon::X,
            Message::View(ViewMessage::AssignProjectCustomSection(path.clone(), None)),
            tokens,
        ));
    }

    let mut menu = column![
        space_tools_menu_action(
            i18n,
            i18n.__("刷新任务"),
            Icon::ArrowRepeat,
            Message::Project(ProjectMessage::ProjectLoadSessions(path.clone())),
            tokens,
        ),
        space_tools_menu_action(
            i18n,
            i18n.__("编辑项目"),
            Icon::Sliders,
            Message::Project(ProjectMessage::ProjectEditOpened(path.clone())),
            tokens,
        ),
        more_menu_divider_with_tokens(tokens),
        section_actions,
        more_menu_divider_with_tokens(tokens),
    ]
    .spacing(3);
    if let Some(label) = desktop_i18n::file_manager::open_directory_label() {
        menu = menu.push(space_tools_menu_action(
            i18n,
            label,
            Icon::FolderOpen,
            Message::Project(ProjectMessage::RecentRevealPressed(path.clone())),
            tokens,
        ));
    }
    if !crate::projects::is_builtin_workspace_project(&path) {
        menu = menu.push(space_tools_menu_action(
            i18n,
            i18n.__("从列表中移除"),
            Icon::Trash,
            Message::Project(ProjectMessage::RecentRemovePressed(path)),
            tokens,
        ));
    }
    let menu_tokens = tokens.cloned();
    container(menu)
        .padding([10, 12])
        .width(Length::Fixed(248.0))
        .style(move |theme| {
            if let Some(tokens) = menu_tokens.as_ref() {
                more_menu_style_with_tokens(tokens)
            } else {
                more_menu_style(theme)
            }
        })
        .into()
}

pub(super) fn space_row_style_with_tokens(
    tokens: &ResolvedGlassTokens,
    selected: bool,
) -> container::Style {
    let radius = tokens.radius_md.clamp(8.0, 10.0);
    container::Style {
        background: selected.then_some(Background::Color(tokens.sidebar_active_pill)),
        border: Border { color: Color::TRANSPARENT, width: 0.0, radius: radius.into() },
        ..Default::default()
    }
}

pub(super) fn space_button(
    app: &ViewInput<'_>,
    i18n: desktop_i18n::I18n,
    space: &WorkSpaceItem,
    icon: Element<'static, Message>,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    const SPACE_ACTION_ICON_SIZE: f32 = 14.0;
    let action_icon = |icon| {
        header_icon_with_tokens(icon, tokens)
            .width(Length::Fixed(SPACE_ACTION_ICON_SIZE))
            .height(Length::Fixed(SPACE_ACTION_ICON_SIZE))
    };

    let switch_tokens = tokens.cloned();
    let switch = button(
        row![icon, text(space.label.clone()).size(14).wrapping(text::Wrapping::None),]
            .spacing(9)
            .align_y(iced::Alignment::Center),
    )
    .on_press(space.message.clone())
    .padding([7, 5])
    .width(Length::Shrink)
    .style(move |theme, status| {
        if let Some(tokens) = switch_tokens.as_ref() {
            navigation_button_style_with_tokens(tokens, status)
        } else {
            navigation_button_style(theme, status)
        }
    });

    let toggle = header_icon_button_sized_with_tokens(
        i18n,
        action_icon(if space.expanded { Icon::ChevronUp } else { Icon::ChevronDown }),
        if space.expanded { i18n.__("收起任务") } else { i18n.__("展开任务") },
        space.toggle_message.clone(),
        false,
        28.0,
        tokens,
    );

    let actions: Element<'static, Message> = if space.hovered || space.tools_open {
        let tools_trigger = header_icon_button_sized_with_tokens(
            i18n,
            action_icon(Icon::DotsThreeVertical),
            i18n.__("空间操作"),
            space.tools_message.clone(),
            space.tools_open,
            30.0,
            tokens,
        );
        BelowOverlay::new(
            tools_trigger,
            space_tools_menu(i18n, space.path.clone(), app.custom_sections, tokens),
        )
        .show(space.tools_open)
        .gap(6.0)
        .on_close(Message::Project(ProjectMessage::ProjectToolsMenuClosed))
        .into()
    } else {
        Space::new().width(Length::Fixed(30.0)).into()
    };

    let path = space.path.clone();
    let row_tokens = tokens.cloned();
    let selected = space.selected;
    mouse_area(
        container(
            row![switch, toggle, Space::new().width(Length::Fill), actions,]
                .spacing(2)
                .align_y(iced::Alignment::Center)
                .width(Length::Fill),
        )
        .width(Length::Fill)
        .style(move |theme| {
            let resolved = resolve_tokens(row_tokens.as_ref(), theme);
            space_row_style_with_tokens(&resolved, selected)
        }),
    )
    .on_enter(Message::Project(ProjectMessage::RecentHovered(Some(path))))
    .on_exit(Message::Project(ProjectMessage::RecentHovered(None)))
    .into()
}

pub(super) fn new_task_button_with_tokens(
    app: &ViewInput<'_>,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let (label, icon, _) = navigation_specs()[0];
    navigation_button_maybe_with_tokens(
        desktop_i18n::I18n::new(app.desktop_locale),
        if app.new_session_creating { "创建中..." } else { label },
        icon,
        (!app.new_session_creating).then_some(Message::View(ViewMessage::ProjectFileNewSession)),
        None,
        false,
        tokens,
    )
}

pub(super) fn navigation_section_with_tokens(
    app: &ViewInput<'_>,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let specs = navigation_specs();
    let i18n = desktop_i18n::I18n::new(app.desktop_locale);
    let navigation = column![new_task_button_with_tokens(app, tokens)]
        .spacing(2)
        .push(navigation_button_with_tokens(
            i18n,
            specs[1].0,
            specs[1].1,
            agent_settings_message(),
            specs[1].2,
            app.navigation_page == Some(NavigationPage::Agents),
            tokens,
        ))
        .push(project_navigation_control(app, tokens));

    #[cfg(not(target_arch = "wasm32"))]
    let navigation = if desktop_ui_controls::shiju_cloud_enabled() {
        navigation
            .push(navigation_button_with_tokens(
                i18n,
                "数字员工",
                Icon::Person,
                Message::DigitalEmployees,
                None,
                app.navigation_page == Some(NavigationPage::DigitalEmployees),
                tokens,
            ))
            .push(navigation_button_with_tokens(
                i18n,
                specs[3].0,
                specs[3].1,
                Message::ShijuApps(ShijuAppsMessage::Open),
                specs[3].2,
                app.navigation_page == Some(NavigationPage::ShijuApps),
                tokens,
            ))
            .push(navigation_button_with_tokens(
                i18n,
                specs[4].0,
                specs[4].1,
                Message::SkillHub(SkillHubMessage::OpenShijuSkills),
                specs[4].2,
                app.navigation_page == Some(NavigationPage::ShijuSkills),
                tokens,
            ))
    } else {
        navigation
    };
    #[cfg(not(target_arch = "wasm32"))]
    let navigation = navigation.push(navigation_button_with_tokens(
        i18n,
        specs[5].0,
        specs[5].1,
        Message::SkillHub(SkillHubMessage::Open),
        specs[5].2,
        app.navigation_page == Some(NavigationPage::ExpertHub),
        tokens,
    ));

    let navigation = navigation.push(navigation_button_with_tokens(
        i18n,
        specs[6].0,
        specs[6].1,
        Message::View(ViewMessage::OpenCron),
        specs[6].2,
        app.navigation_page == Some(NavigationPage::Cron),
        tokens,
    ));
    #[cfg(not(target_arch = "wasm32"))]
    let navigation = navigation.extend(desktop_ui_controls::shiju_cloud_enabled().then(|| {
        navigation_button_with_tokens(
            i18n,
            specs[7].0,
            specs[7].1,
            expert_hub_message(ExpertHubSection::Knowledge),
            specs[7].2,
            app.navigation_page == Some(NavigationPage::Knowledge),
            tokens,
        )
    }));
    navigation.push(more_control_with_tokens(app, tokens)).into()
}

pub(super) fn agent_settings_message() -> Message {
    Message::View(ViewMessage::OpenAgentManagement)
}

pub fn project_navigation_message() -> Message {
    Message::View(ViewMessage::OpenProjects)
}

pub fn project_create_message() -> Message {
    Message::View(ViewMessage::ProjectFileNewProject)
}

pub(super) fn project_navigation_control(
    app: &ViewInput<'_>,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    const CREATE_CONTROL_SIZE: f32 = 30.0;
    let (_, icon, _) = navigation_specs()[2];
    let selected = app.navigation_page == Some(NavigationPage::Projects);
    let switch_tokens = tokens.cloned();
    let switch = button(
        row![
            container(navigation_icon_with_tokens(icon, tokens))
                .width(Length::Fixed(WORK_NAVIGATION_ICON_COLUMN_WIDTH)),
            text(desktop_i18n::I18n::new(app.desktop_locale).__("项目")).size(14),
            Space::new().width(Length::Fill),
        ]
        .spacing(10)
        .align_y(iced::Alignment::Center)
        .width(Length::Fill),
    )
    .on_press(project_navigation_message())
    .padding([9, 11])
    .width(Length::Fill)
    .style(move |theme, status| {
        if let Some(tokens) = switch_tokens.as_ref() {
            navigation_selection_style_with_tokens(tokens, status, selected)
        } else {
            navigation_selection_style(theme, status, selected)
        }
    });

    let create = header_icon_button_sized_with_tokens(
        desktop_i18n::I18n::new(app.desktop_locale),
        header_icon_with_tokens(Icon::Plus, tokens),
        desktop_i18n::I18n::new(app.desktop_locale).__("新建项目"),
        project_create_message(),
        false,
        CREATE_CONTROL_SIZE,
        tokens,
    );

    let content: Element<'static, Message> = if app.work_sidebar_project_nav_hovered {
        Stack::new()
            .push(switch.width(Length::Fill))
            .push(
                container(create)
                    .width(Length::Fill)
                    .align_x(iced::alignment::Horizontal::Right)
                    .align_y(iced::alignment::Vertical::Center)
                    .padding([9, 12]),
            )
            .width(Length::Fill)
            .into()
    } else {
        switch.width(Length::Fill).into()
    };

    mouse_area(content)
        .on_enter(Message::View(ViewMessage::WorkSidebarProjectNavHovered(true)))
        .on_move(|_| Message::View(ViewMessage::WorkSidebarProjectNavHovered(true)))
        .on_exit(Message::View(ViewMessage::WorkSidebarProjectNavHovered(false)))
        .into()
}

pub(super) fn load_more_button(
    i18n: desktop_i18n::I18n,
    remaining: usize,
    message: Message,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let owned = tokens.cloned();
    button(
        text(
            i18n.format("加载更多 · 还有 %u 条", &[remaining.into()])
                .expect("valid pagination template"),
        )
        .size(12)
        .width(Length::Fill)
        .align_x(iced::alignment::Horizontal::Center),
    )
    .on_press(message)
    .padding([8, 9])
    .width(Length::Fill)
    .style(move |theme, status| {
        if let Some(tokens) = owned.as_ref() {
            navigation_button_style_with_tokens(tokens, status)
        } else {
            navigation_button_style(theme, status)
        }
    })
    .into()
}

#[allow(clippy::too_many_arguments)]
fn render_section_header(
    app: &ViewInput<'_>,
    i18n: desktop_i18n::I18n,
    scope: String,
    id: String,
    name: String,
    collapsed: bool,
    has_unread: bool,
    has_chats: bool,
    action_project_path: Option<String>,
    new_chat: Option<(NewSessionPlacement, Option<String>)>,
    allow_delete: bool,
    on_toggle: Message,
) -> Element<'static, Message> {
    use crate::views::project::components::task_status_group::{
        CustomSectionHeaderSpec, custom_section_group_header,
    };

    let menu_key = CustomSectionMenuKey { scope, section_id: id.clone() };
    let menu_open = app.custom_section_menu == Some(&menu_key);
    let sort_mode = app.custom_sections.sort_mode(&id);
    custom_section_group_header(
        i18n,
        CustomSectionHeaderSpec {
            name,
            collapsed,
            sort_mode,
            has_unread,
            has_chats,
            menu_open,
            on_toggle,
            on_toggle_menu: Message::View(ViewMessage::CustomSectionMenuToggled(menu_key)),
            on_close_menu: Message::View(ViewMessage::CustomSectionMenuClosed),
            on_new_chat: new_chat.map(|(placement, project_path)| {
                Message::View(ViewMessage::CreateNewChatInSection { placement, project_path })
            }),
            on_rename: Message::View(ViewMessage::OpenRenameCustomSectionModal(id.clone())),
            on_sort_updated: Message::View(ViewMessage::SetCustomSectionSortMode(
                id.clone(),
                CustomSectionSortMode::Updated,
            )),
            on_sort_manual: Message::View(ViewMessage::SetCustomSectionSortMode(
                id.clone(),
                CustomSectionSortMode::Manual,
            )),
            on_mark_all_read: Message::View(ViewMessage::MarkCustomSectionAllRead {
                section_id: id.clone(),
                project_path: action_project_path.clone(),
            }),
            on_archive_chats: Message::View(ViewMessage::ArchiveCustomSectionChats {
                section_id: id.clone(),
                project_path: action_project_path,
            }),
            on_create_section: Message::View(ViewMessage::OpenCreateCustomSectionModal),
            on_delete_section: allow_delete
                .then(|| Message::View(ViewMessage::DeleteCustomSection(id))),
        },
    )
}

fn wrap_manual_section_item(
    app: &ViewInput<'_>,
    i18n: desktop_i18n::I18n,
    row_el: Element<'static, Message>,
    scope: &str,
    section_id: &str,
    kind: CustomSectionItemKind,
    item_id: &str,
    visible: &[String],
    handle_size: f32,
) -> Element<'static, Message> {
    use crate::project_order::view::{DragView, drop_target, with_handle};

    if app.custom_sections.sort_mode(section_id) != CustomSectionSortMode::Manual {
        return row_el;
    }
    let active_drag = app
        .custom_section_drag
        .filter(|drag| drag.scope == scope && drag.section_id == section_id && drag.kind == kind)
        .map(|drag| DragView { source: &drag.source, target: drag.target.as_deref() });

    let scope_owned = scope.to_owned();
    let sec_owned = section_id.to_owned();
    let visible_owned = visible.to_vec();
    let with_grip = with_handle(row_el, handle_size, 4, i18n, item_id, active_drag.as_ref(), {
        let scope = scope_owned.clone();
        let section_id = sec_owned.clone();
        let visible = visible_owned.clone();
        move |event| {
            Message::View(ViewMessage::CustomSectionDrag {
                scope: scope.clone(),
                section_id: section_id.clone(),
                kind,
                visible: visible.clone(),
                event,
            })
        }
    });
    drop_target(with_grip, item_id, active_drag.as_ref(), true, move |event| {
        Message::View(ViewMessage::CustomSectionDrag {
            scope: scope_owned.clone(),
            section_id: sec_owned.clone(),
            kind,
            visible: visible_owned.clone(),
            event,
        })
    })
}

fn wrap_session_group_header_drop_target(
    app: &ViewInput<'_>,
    header: Element<'static, Message>,
    scope: &str,
    group_section_id: &str,
    header_target_id: &str,
    is_status_group: bool,
) -> Element<'static, Message> {
    use crate::project_order::view::{DragEvent, SectionDropZoneSpec, section_drop_zone};

    let header =
        if is_status_group { container(header).width(Length::Fill).into() } else { header };
    let Some(drag) =
        app.custom_section_drag.filter(|drag| drag.kind == CustomSectionItemKind::Session)
    else {
        return header;
    };
    let can_drop =
        app.custom_sections.can_accept_session_drop(drag, group_section_id, Some(header_target_id));
    let highlighted = can_drop
        && (drag.target.as_deref() == Some(header_target_id)
            || (!is_status_group
                && drag.section_id != group_section_id
                && drag.target_section_id.as_deref() == Some(group_section_id)));
    let on_hover = can_drop.then(|| {
        let scope = scope.to_owned();
        let section_id = group_section_id.to_owned();
        let target = header_target_id.to_owned();
        Box::new(move || {
            Message::View(ViewMessage::CustomSectionDrag {
                scope: scope.clone(),
                section_id: section_id.clone(),
                kind: CustomSectionItemKind::Session,
                visible: Vec::new(),
                event: DragEvent::Hover(target.clone()),
            })
        }) as Box<dyn Fn() -> Message>
    });
    let on_leave = can_drop.then(|| {
        let scope = scope.to_owned();
        let section_id = group_section_id.to_owned();
        let target = header_target_id.to_owned();
        Box::new(move || {
            Message::View(ViewMessage::CustomSectionDrag {
                scope: scope.clone(),
                section_id: section_id.clone(),
                kind: CustomSectionItemKind::Session,
                visible: Vec::new(),
                event: DragEvent::Leave(target.clone()),
            })
        }) as Box<dyn Fn() -> Message>
    });
    section_drop_zone(
        header,
        true,
        SectionDropZoneSpec {
            can_drop,
            highlighted,
            radius: 6.0,
            fill_bg: true,
            on_hover,
            on_leave,
        },
    )
}

#[allow(clippy::too_many_arguments)]
fn wrap_session_item_drag_and_drop(
    app: &ViewInput<'_>,
    i18n: desktop_i18n::I18n,
    mut row_el: Element<'static, Message>,
    scope: &str,
    group_section_id: &str,
    session_id: &str,
    visible: &[String],
    can_start_drag: bool,
) -> Element<'static, Message> {
    use crate::project_order::view::{
        DragEvent, DragView, SectionDropZoneSpec, row_drag_source, section_drop_zone, with_handle,
    };

    let session_drag =
        app.custom_section_drag.filter(|drag| drag.kind == CustomSectionItemKind::Session);
    let any_drag_active = app.custom_section_drag.is_some();
    let is_drag_source = session_drag.is_some_and(|drag| drag.source == session_id);

    let is_manual_section =
        app.custom_sections.sort_mode(group_section_id) == CustomSectionSortMode::Manual;
    if is_manual_section && (!any_drag_active || is_drag_source) {
        let active_view = session_drag
            .filter(|drag| drag.scope == scope && drag.section_id == group_section_id)
            .map(|drag| DragView { source: &drag.source, target: drag.target.as_deref() });
        let scope_owned = scope.to_owned();
        let sec_owned = group_section_id.to_owned();
        let visible_owned = visible.to_vec();
        row_el =
            with_handle(row_el, 20.0, 4, i18n, session_id, active_view.as_ref(), move |event| {
                Message::View(ViewMessage::CustomSectionDrag {
                    scope: scope_owned.clone(),
                    section_id: sec_owned.clone(),
                    kind: CustomSectionItemKind::Session,
                    visible: visible_owned.clone(),
                    event,
                })
            });
    }

    let on_start = ((can_start_drag || is_manual_section) && !any_drag_active).then(|| {
        let scope = scope.to_owned();
        let section_id = group_section_id.to_owned();
        let visible = visible.to_vec();
        let source = session_id.to_owned();
        Box::new(move || {
            Message::View(ViewMessage::CustomSectionDrag {
                scope: scope.clone(),
                section_id: section_id.clone(),
                kind: CustomSectionItemKind::Session,
                visible: visible.clone(),
                event: DragEvent::Start(source.clone()),
            })
        }) as Box<dyn Fn() -> Message>
    });

    let row_el = row_drag_source(row_el, on_start, is_drag_source, any_drag_active);
    let Some(drag) = session_drag else {
        return row_el;
    };
    if is_drag_source {
        return row_el;
    }

    let can_drop =
        app.custom_sections.can_accept_session_drop(drag, group_section_id, Some(session_id));
    let highlighted = can_drop
        && drag.target.as_deref() == Some(session_id)
        && drag.target_section_id.as_deref() == Some(group_section_id);
    let on_hover = can_drop.then(|| {
        let scope = scope.to_owned();
        let section_id = group_section_id.to_owned();
        let visible = visible.to_vec();
        let target = session_id.to_owned();
        Box::new(move || {
            Message::View(ViewMessage::CustomSectionDrag {
                scope: scope.clone(),
                section_id: section_id.clone(),
                kind: CustomSectionItemKind::Session,
                visible: visible.clone(),
                event: DragEvent::Hover(target.clone()),
            })
        }) as Box<dyn Fn() -> Message>
    });
    let on_leave = can_drop.then(|| {
        let scope = scope.to_owned();
        let section_id = group_section_id.to_owned();
        let visible = visible.to_vec();
        let target = session_id.to_owned();
        Box::new(move || {
            Message::View(ViewMessage::CustomSectionDrag {
                scope: scope.clone(),
                section_id: section_id.clone(),
                kind: CustomSectionItemKind::Session,
                visible: visible.clone(),
                event: DragEvent::Leave(target.clone()),
            })
        }) as Box<dyn Fn() -> Message>
    });
    section_drop_zone(
        row_el,
        true,
        SectionDropZoneSpec {
            can_drop,
            highlighted,
            radius: 8.0,
            fill_bg: drag.section_id != group_section_id && !is_manual_section,
            on_hover,
            on_leave,
        },
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn push_grouped_tasks(
    app: &ViewInput<'_>,
    mut list: iced::widget::Column<'static, Message>,
    i18n: desktop_i18n::I18n,
    scope: &str,
    project_path: Option<&str>,
    groups: &[WorkTaskGroup],
    render: &dyn Fn(&WorkTaskItem) -> TaskPresentation,
    tokens: Option<&ResolvedGlassTokens>,
    toggle_status: impl Fn(TaskStatusGroup) -> Message,
    toggle_custom: impl Fn(String) -> Message,
) -> iced::widget::Column<'static, Message> {
    let can_start_drag = !app.custom_sections.sections.is_empty() || groups.len() > 1;

    for (index, group) in groups.iter().enumerate() {
        if index > 0 {
            list = list.push(Space::new().height(Length::Fixed(4.0)));
        }
        if let TaskGroupKey::Status(
            status @ (TaskStatusGroup::Snoozed | TaskStatusGroup::Settled),
        ) = &group.key
        {
            list = list.push(
                crate::views::project::components::task_status_group::task_status_group_header(
                    i18n,
                    *status,
                    group.collapsed,
                    toggle_status(*status),
                ),
            );
            if !group.collapsed {
                for task in &group.items {
                    list = list.push(task_button(app, task, render, tokens));
                }
            }
            continue;
        }
        let action_project_path = project_path.map(str::to_owned);
        let (group_sec_id, header_target_id, is_status_group, header) = match &group.key {
            TaskGroupKey::Status(TaskStatusGroup::Pinned) => {
                let display_name = app
                    .custom_sections
                    .section_display_name(SPACE_GROUP_PINNED_KEY, i18n.__("置顶"))
                    .to_owned();
                (
                    SPACE_GROUP_PINNED_KEY,
                    format!("{SECTION_HEADER_DROP_PREFIX}{SPACE_GROUP_PINNED_KEY}"),
                    false,
                    render_section_header(
                        app,
                        i18n,
                        scope.to_owned(),
                        SPACE_GROUP_PINNED_KEY.to_owned(),
                        display_name,
                        group.collapsed,
                        group.has_unread,
                        group.total > 0,
                        action_project_path.clone(),
                        Some((NewSessionPlacement::Pinned, action_project_path)),
                        false,
                        toggle_status(TaskStatusGroup::Pinned),
                    ),
                )
            }
            TaskGroupKey::Status(status) => {
                let sec_key = status.section_key();
                let display_name = app
                    .custom_sections
                    .section_display_name(sec_key, i18n.__(status.label()))
                    .to_owned();
                (
                    sec_key,
                    format!("{SECTION_HEADER_DROP_PREFIX}status:{}", status.as_str()),
                    true,
                    render_section_header(
                        app,
                        i18n,
                        scope.to_owned(),
                        sec_key.to_owned(),
                        display_name,
                        group.collapsed,
                        group.has_unread,
                        group.total > 0,
                        action_project_path,
                        None,
                        false,
                        toggle_status(*status),
                    ),
                )
            }
            TaskGroupKey::Custom { id, name } => (
                id.as_str(),
                format!("{SECTION_HEADER_DROP_PREFIX}{id}"),
                false,
                render_section_header(
                    app,
                    i18n,
                    scope.to_owned(),
                    id.clone(),
                    name.clone(),
                    group.collapsed,
                    group.has_unread,
                    group.total > 0,
                    action_project_path.clone(),
                    Some((NewSessionPlacement::CustomSection(id.clone()), action_project_path)),
                    true,
                    toggle_custom(id.clone()),
                ),
            ),
        };
        let header = wrap_session_group_header_drop_target(
            app,
            header,
            scope,
            group_sec_id,
            &header_target_id,
            is_status_group,
        );
        list = list.push(header);
        if !group.collapsed {
            let visible_ids: Vec<String> = group
                .items
                .iter()
                .filter(|task| !task.details.pending)
                .map(|task| task.id.clone())
                .collect();
            for task in &group.items {
                let row_el = task_button(app, task, render, tokens);
                let row_el = if task.details.pending {
                    row_el
                } else {
                    wrap_session_item_drag_and_drop(
                        app,
                        i18n,
                        row_el,
                        scope,
                        group_sec_id,
                        &task.id,
                        &visible_ids,
                        can_start_drag,
                    )
                };
                list = list.push(row_el);
            }
        }
    }
    list
}

fn empty_list_hint(
    label: &'static str,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let owned = tokens.cloned();
    container(text(label).size(12).style(move |theme: &Theme| text::Style {
        color: Some(resolve_tokens(owned.as_ref(), theme).text_subtle),
    }))
    .padding([7, 9])
    .width(Length::Fill)
    .into()
}

pub(super) fn tasks_section_with_tokens(
    app: &ViewInput<'_>,
    model: &WorkSidebarModel,
    render: &dyn Fn(&WorkTaskItem) -> TaskPresentation,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let i18n = desktop_i18n::I18n::new(app.desktop_locale);
    let mut tasks = column![].spacing(3);
    if model.task_total == 0 && model.task_groups.is_empty() {
        tasks = tasks.push(empty_list_hint(i18n.__("暂无任务"), tokens));
    } else {
        tasks = push_grouped_tasks(
            app,
            tasks,
            i18n,
            "work_tasks",
            None,
            &model.task_groups,
            render,
            tokens,
            |group| Message::View(ViewMessage::WorkTaskGroupToggled(group)),
            |sec_id| Message::View(ViewMessage::WorkCustomSectionToggled(sec_id)),
        );
        if model.task_total == 0 {
            tasks = tasks.push(empty_list_hint(i18n.__("暂无任务"), tokens));
        } else if model.task_hidden_count > 0 {
            tasks = tasks.push(load_more_button(
                i18n,
                model.task_hidden_count,
                Message::View(ViewMessage::WorkSidebarLoadMorePressed),
                tokens,
            ));
        }
    }
    tasks
        .width(Length::Fill)
        .padding(iced::Padding {
            top: 0.0,
            right: WORK_SIDEBAR_SCROLLBAR_GUTTER,
            bottom: WORK_SIDEBAR_SCROLL_BOTTOM_PADDING,
            left: 0.0,
        })
        .into()
}

pub(super) fn spaces_section_with_tokens(
    app: &ViewInput<'_>,
    model: &WorkSidebarModel,
    render: &dyn Fn(&WorkTaskItem) -> TaskPresentation,
    space_icon: &dyn Fn(&WorkSpaceItem) -> Element<'static, Message>,
    tokens: Option<&ResolvedGlassTokens>,
) -> Element<'static, Message> {
    let i18n = desktop_i18n::I18n::new(app.desktop_locale);
    let mut spaces = column![].spacing(2);
    if model.spaces.is_empty() && model.space_groups.is_empty() {
        spaces = spaces.push(empty_list_hint(i18n.__("暂无空间"), tokens));
    } else {
        for (group_index, space_group) in model.space_groups.iter().enumerate() {
            if group_index > 0 {
                spaces = spaces.push(Space::new().height(Length::Fixed(4.0)));
            }
            let collapse_key = space_group.key.collapse_key().to_owned();
            let toggle = Message::View(ViewMessage::WorkSpaceSectionToggled(collapse_key));
            let header = match &space_group.key {
                SpaceGroupKey::Pinned => {
                    let header_target_id =
                        format!("{SECTION_HEADER_DROP_PREFIX}space:{SPACE_GROUP_PINNED_KEY}");
                    let display_name = app
                        .custom_sections
                        .section_display_name(SPACE_GROUP_PINNED_KEY, i18n.__("置顶"))
                        .to_owned();
                    wrap_session_group_header_drop_target(
                        app,
                        render_section_header(
                            app,
                            i18n,
                            "work_spaces".to_owned(),
                            SPACE_GROUP_PINNED_KEY.to_owned(),
                            display_name,
                            space_group.collapsed,
                            space_group.has_unread,
                            space_group.has_chats,
                            None,
                            Some((
                                NewSessionPlacement::Pinned,
                                space_group.default_project_path.clone(),
                            )),
                            false,
                            toggle,
                        ),
                        "work_spaces",
                        SPACE_GROUP_PINNED_KEY,
                        &header_target_id,
                        false,
                    )
                }
                SpaceGroupKey::Projects => {
                    let display_name = app
                        .custom_sections
                        .section_display_name(SPACE_GROUP_PROJECTS_KEY, i18n.__("项目"))
                        .to_owned();
                    render_section_header(
                        app,
                        i18n,
                        "work_spaces".to_owned(),
                        SPACE_GROUP_PROJECTS_KEY.to_owned(),
                        display_name,
                        space_group.collapsed,
                        space_group.has_unread,
                        space_group.has_chats,
                        None,
                        None,
                        false,
                        toggle,
                    )
                }
                SpaceGroupKey::Custom { id, name } => {
                    let header_target_id = format!("{SECTION_HEADER_DROP_PREFIX}space:{id}");
                    wrap_session_group_header_drop_target(
                        app,
                        render_section_header(
                            app,
                            i18n,
                            "work_spaces".to_owned(),
                            id.clone(),
                            name.clone(),
                            space_group.collapsed,
                            space_group.has_unread,
                            space_group.has_chats,
                            None,
                            Some((
                                NewSessionPlacement::CustomSection(id.clone()),
                                space_group.default_project_path.clone(),
                            )),
                            true,
                            toggle,
                        ),
                        "work_spaces",
                        id.as_str(),
                        &header_target_id,
                        false,
                    )
                }
            };
            spaces = spaces.push(header);
            if !space_group.collapsed {
                let space_sec_id = space_group.key.collapse_key();
                let visible_paths: Vec<String> = if app.custom_sections.sort_mode(space_sec_id)
                    == CustomSectionSortMode::Manual
                {
                    space_group
                        .spaces
                        .iter()
                        .filter_map(|&idx| model.spaces.get(idx).map(|s| s.path.clone()))
                        .collect()
                } else {
                    Vec::new()
                };
                for &space_idx in &space_group.spaces {
                    let Some(space) = model.spaces.get(space_idx) else {
                        continue;
                    };
                    let space_row = space_button(app, i18n, space, space_icon(space), tokens);
                    let space_row = wrap_manual_section_item(
                        app,
                        i18n,
                        space_row,
                        "work_spaces",
                        space_sec_id,
                        CustomSectionItemKind::Project,
                        &space.path,
                        &visible_paths,
                        22.0,
                    );
                    spaces = spaces.push(space_row);
                    if space.expanded {
                        let space_path = space.path.clone();
                        let inner_path = space.path.clone();
                        let inner_scope = format!("work_space:{}", space.path);
                        spaces = push_grouped_tasks(
                            app,
                            spaces,
                            i18n,
                            &inner_scope,
                            Some(&space.path),
                            &space.session_groups,
                            render,
                            tokens,
                            move |group| {
                                Message::View(ViewMessage::WorkSpaceTaskGroupToggled(
                                    space_path.clone(),
                                    group,
                                ))
                            },
                            move |sec_id| {
                                Message::View(ViewMessage::WorkSpaceInnerCustomSectionToggled(
                                    inner_path.clone(),
                                    sec_id,
                                ))
                            },
                        );
                        if space.session_hidden_count > 0 {
                            spaces = spaces.push(load_more_button(
                                i18n,
                                space.session_hidden_count,
                                Message::View(ViewMessage::WorkSidebarSpaceTasksLoadMorePressed(
                                    space.path.clone(),
                                )),
                                tokens,
                            ));
                        }
                    }
                }
            }
        }
        if model.spaces.is_empty() {
            spaces = spaces.push(empty_list_hint(i18n.__("暂无空间"), tokens));
        } else if model.spaces.len() < model.space_total {
            spaces = spaces.push(load_more_button(
                i18n,
                model.space_total - model.spaces.len(),
                Message::View(ViewMessage::WorkSidebarLoadMorePressed),
                tokens,
            ));
        }
    }
    spaces
        .width(Length::Fill)
        .padding(iced::Padding {
            top: 0.0,
            right: WORK_SIDEBAR_SCROLLBAR_GUTTER,
            bottom: WORK_SIDEBAR_SCROLL_BOTTOM_PADDING,
            left: 0.0,
        })
        .into()
}
