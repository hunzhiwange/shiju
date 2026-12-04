use crate::app::components::system_settings_common::{
    icon_svg, primary_action_btn_style, rounded_action_btn_style, settings_close_button,
    settings_divider, settings_error_banner, settings_modal_card, settings_modal_header,
    settings_muted_text_style, settings_panel_style, settings_text_input,
};
use crate::app::i18n::I18n;
use crate::app::message::TaskBoardMessage;
use crate::app::{App, Message, Screen};
use desktop_assets::assets::Icon;
use desktop_task_board::message::WorkProjectAccessEvent as Event;
use desktop_task_board::work_views::{
    WORK_PROJECT_ACCESS_MEMBER_INPUT_ID, WorkProjectAccessEditor, WorkProjectPropertiesState,
};
use desktop_ui_controls::system_settings_common::panels::settings_modal_overlay_with_escape;
use iced::widget::{button, column, container, radio, row, scrollable, text};
use iced::{Alignment, Element, Length};
use vw_api_project::{ProjectAccessResponse, ProjectVisibility};
use vw_api_transport::DEFAULT_USER_ID;

pub(in crate::app) fn is_open(app: &App) -> bool {
    state(app).is_some_and(|state| state.access_editor.is_some())
}

fn state(app: &App) -> Option<&WorkProjectPropertiesState> {
    if app.navigation_tabs.screen != Screen::TaskBoard || app.navigation_panels.show_system_settings
    {
        return None;
    }
    app.task_board.work_project.as_ref().map(|project| &project.properties)
}

pub(in crate::app) fn with_dialog<'a>(
    app: &'a App,
    base: Element<'a, Message>,
) -> Element<'a, Message> {
    let Some(state) = state(app) else { return base };
    let Some(editor) = &state.access_editor else { return base };
    let Some(snapshot) = &state.snapshot else { return base };
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let name = desktop_workspace::basic::display_name_for_path(
        &app.workspace_state.recent_projects_meta,
        &snapshot.project_path,
    );
    let title = i18n
        .format("「%s」的访问权限", &[name.into()])
        .unwrap_or_else(|_| i18n.__("访问权限").to_owned());
    let close = event(Event::Close);
    let close_button = if editor.saving {
        iced::widget::Space::new().into()
    } else {
        settings_close_button(close.clone())
    };
    let header = settings_modal_header(
        text(title).size(19).wrapping(text::Wrapping::WordOrGlyph),
        close_button,
    );
    let loading = editor.request.is_some();
    let access = snapshot.access.as_ref();
    let editable = !loading && access.is_some_and(|access| access.can_manage);
    let mut body = column![
        text(i18n.__("控制谁能查看项目及其中的任务、评论和附件。"))
            .size(13)
            .style(settings_muted_text_style)
            .wrapping(text::Wrapping::WordOrGlyph),
    ]
    .spacing(12);
    if let Some(access) = access {
        body = body.push(
            container(column![
                choice(i18n, ProjectVisibility::All, editor.visibility, editable),
                settings_divider(),
                choice(i18n, ProjectVisibility::Members, editor.visibility, editable),
            ])
            .width(Length::Fill)
            .style(settings_panel_style),
        );
        if editor.visibility == ProjectVisibility::Members {
            body = body.push(members(i18n, state, access, editor, editable));
        }
        if !access.can_manage {
            let message = if access.user.as_ref() == DEFAULT_USER_ID {
                "请使用绑定用户的网关凭据管理项目权限。"
            } else {
                "仅项目所有者可修改访问权限。"
            };
            body = body.push(
                text(i18n.__(message))
                    .size(12)
                    .style(settings_muted_text_style)
                    .wrapping(text::Wrapping::WordOrGlyph),
            );
        }
    }
    if loading && !editor.saving {
        body = body.push(text(i18n.__("加载中…")).size(13).style(settings_muted_text_style));
    }
    if let Some(error) = editor.error {
        body = body.push(settings_error_banner(i18n.__(error)));
    }
    let mut actions = row![].spacing(8);
    if matches!(editor.error, Some("加载项目访问权限失败" | "项目访问权限已变更，请刷新后重试"))
    {
        actions = actions.push(
            button(text(i18n.__("刷新")).size(13))
                .padding([7, 12])
                .style(rounded_action_btn_style)
                .on_press_maybe((!loading).then(|| event(Event::Reload))),
        );
    }
    actions = actions.push(
        button(text(i18n.__(if editor.saving { "保存中…" } else { "完成" })).size(13))
            .padding([7, 12])
            .style(primary_action_btn_style)
            .on_press_maybe(
                (!loading).then(|| event(if editable { Event::Save } else { Event::Close })),
            ),
    );
    let body = scrollable(container(body).width(Length::Fill).padding([0, 7]))
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new().width(4).scroller_width(4),
        ))
        .height(Length::Shrink);
    let card = settings_modal_card(
        column![header, body, settings_divider(), container(actions).align_right(Length::Fill)]
            .spacing(13),
    )
    .width(Length::Fill)
    .max_width(480);
    settings_modal_overlay_with_escape(base, close, card)
}

pub(super) fn label(visibility: ProjectVisibility) -> &'static str {
    match visibility {
        ProjectVisibility::All => "全部",
        ProjectVisibility::Members => "仅项目成员",
    }
}

pub(super) fn marker(visibility: ProjectVisibility) -> Icon {
    match visibility {
        ProjectVisibility::All => Icon::Globe,
        ProjectVisibility::Members => Icon::ShieldLock,
    }
}

fn choice(
    i18n: I18n,
    visibility: ProjectVisibility,
    selected: ProjectVisibility,
    editable: bool,
) -> Element<'static, Message> {
    let control = radio(i18n.__(label(visibility)), visibility, Some(selected), |value| {
        event(Event::Select(value))
    })
    .size(16)
    .text_size(14);
    let control: Element<'_, Message> = if editable {
        control.into()
    } else {
        desktop_ui_controls::system_settings_common::panels::settings_inactive_view(control.into())
    };
    container(
        row![icon_svg(marker(visibility), 15.0), control].spacing(9).align_y(Alignment::Center),
    )
    .padding([9, 12])
    .width(Length::Fill)
    .into()
}

fn members<'a>(
    i18n: I18n,
    state: &'a WorkProjectPropertiesState,
    current: &'a ProjectAccessResponse,
    editor: &'a WorkProjectAccessEditor,
    editable: bool,
) -> Element<'a, Message> {
    let owner = current.access.owner.as_ref().unwrap_or(&current.user);
    let name = |id: &'a vw_api_transport::UserId| {
        state
            .member
            .as_ref()
            .filter(|member| member.id == id.as_ref() && !member.name.is_empty())
            .map_or(id.as_ref(), |member| member.name.as_str())
    };
    let member_label = |id: &'a vw_api_transport::UserId| {
        text(name(id)).size(13).width(Length::Fill).wrapping(text::Wrapping::WordOrGlyph)
    };
    let mut list = column![
        row![
            member_label(owner),
            text(i18n.__("所有者")).size(12).style(settings_muted_text_style),
        ]
        .padding([4, 3])
        .spacing(8)
    ]
    .spacing(4);
    for member in &editor.members {
        let mut entry = row![member_label(member)].align_y(Alignment::Center);
        if editable {
            entry = entry.push(
                button(text(i18n.__("移除")).size(12))
                    .padding([4, 7])
                    .style(rounded_action_btn_style)
                    .on_press(event(Event::RemoveMember(member.clone()))),
            );
        }
        list = list.push(entry.padding([2, 3]));
    }
    let mut content = column![text(i18n.__("项目成员")).size(14), list,].spacing(7);
    if editable {
        let input = settings_text_input(i18n.__("网关用户 ID"), &editor.input)
            .id(WORK_PROJECT_ACCESS_MEMBER_INPUT_ID)
            .width(Length::Fill)
            .on_input(|value| event(Event::MemberInput(value)))
            .on_submit(event(Event::AddMember));
        let add = button(text(i18n.__("添加")).size(13))
            .padding([6, 10])
            .style(rounded_action_btn_style)
            .on_press_maybe((!editor.input.trim().is_empty()).then(|| event(Event::AddMember)));
        content = content.push(row![input, add].spacing(8).align_y(Alignment::Center));
    }
    content.into()
}

fn event(event: Event) -> Message {
    TaskBoardMessage::WorkProjectAccess(event).into()
}
