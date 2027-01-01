use super::*;
use desktop_config::config_desktop::{PreferencesScope, preferences_scope};
use desktop_ui_controls::system_settings_common::primary_action_btn_style;
#[cfg(target_os = "macos")]
use desktop_ui_controls::system_settings_common::settings_toggle;
use desktop_web_runtime::work_browser::normalize_tab_address;
use gateway_desktop_settings::{
    GatewayDesktopSettingsClient,
    browser::{Bookmark, BrowserData},
};
use iced::widget::column;

#[derive(Default)]
pub(super) struct Library {
    data: Option<BrowserData>,
    scope: Option<PreferencesScope>,
    request: u64,
    busy: bool,
    pending: Option<(String, String)>,
    confirm_remove: Option<String>,
    query: String,
    name: String,
    folder: String,
    url: String,
    editing: Option<String>,
}

impl Library {
    fn reset(&mut self) {
        self.name.clear();
        self.folder.clear();
        self.url.clear();
        self.editing = None;
    }

    fn edit(&mut self, url: String, name: String) {
        self.reset();
        self.query.clear();
        if let Some(item) = self.data.iter().flat_map(|d| &d.bookmarks).find(|b| b.url == url) {
            self.name = item.name.clone();
            self.folder = item.folder.clone();
            self.editing = Some(url.clone());
        } else {
            self.name = name;
        }
        self.url = url;
    }
}

#[derive(Clone, Debug)]
pub enum Action {
    Refresh,
    Loaded(u64, Result<BrowserData, ()>, Option<&'static str>),
    Offer(bool),
    Fill(bool),
    Forget(String),
    Confirm(String),
    CancelForget,
    Search(String),
    Name(String),
    Folder(String),
    Url(String),
    Edit(String),
    Open(String),
    Remove(String),
    Save,
    Cancel,
}

pub(super) fn update(app: &mut App, action: Action) -> Task<Message> {
    let endpoint = crate::app::config::gateway_client_endpoint();
    let scope = preferences_scope(&endpoint);
    let state = &mut app.webview_downloads.library;
    if state.scope.as_ref() != Some(&scope) {
        *state = Library {
            scope: Some(scope),
            request: state.request.wrapping_add(1),
            ..Default::default()
        };
        if !matches!(action, Action::Refresh) {
            return update(app, Action::Refresh);
        }
    }
    match action {
        Action::Loaded(id, result, notice) => {
            if id != state.request {
                return Task::none();
            }
            state.busy = false;
            let Ok(data) = result else {
                state.data = None;
                return app.show_localized_toast(
                    ToastKind::Error,
                    "浏览器数据同步失败，请刷新重试",
                    vec![],
                );
            };
            state.data = Some(data);
            state.confirm_remove = None;
            if matches!(notice, Some("已保存收藏" | "已移除收藏")) {
                state.reset();
                state.query.clear();
            }
            if let Some((url, name)) = state.pending.take() {
                state.edit(url, name);
            }
            if let Some(label) = notice {
                return app.show_localized_toast(ToastKind::Success, label, vec![]);
            }
        }
        _ if state.busy => return Task::none(),
        Action::Refresh => return sync(state, None),
        Action::Confirm(site) => state.confirm_remove = Some(site),
        Action::CancelForget => state.confirm_remove = None,
        Action::Offer(_) | Action::Fill(_) | Action::Forget(_) => {
            let Some(mut data) = state.data.clone() else { return Task::none() };
            match action {
                Action::Offer(v) => data.offer_save = v,
                Action::Fill(v) => data.autofill = v,
                Action::Forget(site) if state.confirm_remove.as_ref() == Some(&site) => {
                    data.logins.remove(&site);
                }
                _ => return Task::none(),
            }
            return sync(state, Some((data, "已更新密码管理设置")));
        }
        Action::Name(value) => state.name = value,
        Action::Folder(value) => state.folder = value,
        Action::Url(value) => state.url = value,
        Action::Search(value) => state.query = value,
        Action::Cancel => state.reset(),
        Action::Edit(url) => state.edit(url, String::new()),
        Action::Open(url) => {
            if let Some(url) = normalize_tab_address(&url) {
                return crate::app::resource_tabs::open_bookmark(app, url);
            }
            return app.show_localized_toast(ToastKind::Error, "请输入有效的网址", vec![]);
        }
        Action::Save | Action::Remove(_) => {
            let Some(mut data) = state.data.clone() else { return Task::none() };
            let items = &mut data.bookmarks;
            let notice = if let Action::Remove(url) = action {
                items.retain(|b| b.url != url);
                "已移除收藏"
            } else {
                let Some(url) = normalize_tab_address(&state.url) else {
                    return app.show_localized_toast(ToastKind::Error, "请输入有效的网址", vec![]);
                };
                if state.folder.contains(['/', '\\']) {
                    return app.show_localized_toast(ToastKind::Error, "仅支持一级文件夹", vec![]);
                }
                if items.iter().any(|b| b.url == url && Some(&b.url) != state.editing.as_ref()) {
                    return app.show_localized_toast(ToastKind::Error, "该网址已收藏", vec![]);
                }
                items.retain(|b| Some(&b.url) != state.editing.as_ref());
                let name = state.name.trim();
                items.push(Bookmark {
                    name: if name.is_empty() { url.clone() } else { name.to_owned() },
                    folder: state.folder.trim().to_owned(),
                    url,
                });
                items.sort_by(|a, b| a.folder.cmp(&b.folder).then(a.name.cmp(&b.name)));
                "已保存收藏"
            };
            return sync(state, Some((data, notice)));
        }
    }
    Task::none()
}

fn sync(state: &mut Library, change: Option<(BrowserData, &'static str)>) -> Task<Message> {
    let endpoint = crate::app::config::gateway_client_endpoint();
    if state.scope.as_ref() != Some(&preferences_scope(&endpoint)) {
        return Task::none();
    }
    state.busy = true;
    state.request = state.request.wrapping_add(1);
    let id = state.request;
    let notice = change.as_ref().map(|(_, label)| *label);
    Task::perform(
        async move {
            let transport = gateway_http::GatewayTransport::new(endpoint).map_err(|_| ())?;
            let client = GatewayDesktopSettingsClient::new(transport);
            if let Some((data, _)) = change {
                if !client.save_browser_data(&data).await.map_err(|_| ())? {
                    return Err(());
                }
            }
            client.browser_data().await.map_err(|_| ())
        },
        move |result| message(Event::Library(Action::Loaded(id, result, notice))),
    )
}

pub(super) fn open_page(app: &mut App, passwords: bool) -> Task<Message> {
    let (id, title, screen) = if passwords {
        ("webview-passwords", "密码和自动填充", Screen::WebviewPasswords)
    } else {
        ("webview-bookmarks", "收藏夹", Screen::WebviewBookmarks)
    };
    super::open_tab(app, id, title, screen)
}

pub(super) fn bookmark(app: &mut App, url: String, name: String) -> Task<Message> {
    let task = open_page(app, false);
    let state = &mut app.webview_downloads.library;
    state.pending = Some((url, name));
    if state.busy { task } else { Task::batch([task, update(app, Action::Refresh)]) }
}

pub(crate) fn view(app: &App, passwords: bool) -> Element<'_, Message> {
    let state = &app.webview_downloads.library;
    let i18n = I18n::new(app.general_settings.desktop_locale);
    let mut body = column![].spacing(12);
    let control = |label, event| {
        action(i18n.__(label), Some(Event::Library(event)), rounded_action_btn_style)
    };
    let title = if passwords { "密码和自动填充" } else { "收藏夹" };
    let refresh = if passwords {
        control("刷新", Action::Refresh)
    } else {
        icon_action(
            Icon::ArrowClockwise,
            i18n.__("刷新"),
            Some(Event::Library(Action::Refresh)),
        )
    };
    body = body.push(
        row![
            text(i18n.__(title)).size(22).font(semibold()).width(Length::Fill),
            refresh
        ]
        .align_y(Alignment::Center),
    );
    if state.busy {
        body = body.push(text(i18n.__("加载中")));
    } else if state.data.is_none() {
        body = body.push(text(i18n.__("浏览器数据同步失败，请刷新重试")));
    } else if passwords {
        if let Some(data) = &state.data {
            #[cfg(not(target_os = "macos"))]
            {
                body = body.push(text(i18n.__("登录保存和自动填充目前仅支持 macOS 内置浏览器。")));
            }
            #[cfg(target_os = "macos")]
            {
                body = body
                    .push(
                        text(
                            i18n.__(
                                "仅在本机的 HTTPS 登录表单中填充。每个网站保存一组账号和密码。",
                            ),
                        )
                        .style(settings_muted_text_style),
                    )
                    .push(row![
                        text(i18n.__("登录时询问是否保存密码")).width(Length::Fill),
                        settings_toggle(data.offer_save)
                            .on_toggle(|v| message(Event::Library(Action::Offer(v))))
                    ])
                    .push(row![
                        text(i18n.__("自动填充账号和密码")).width(Length::Fill),
                        settings_toggle(data.autofill)
                            .on_toggle(|v| message(Event::Library(Action::Fill(v))))
                    ]);
            }
            body =
                body.push(settings_divider()).push(text(i18n.__("已保存的网站")).font(semibold()));
            if data.logins.is_empty() {
                body =
                    body.push(text(i18n.__("暂无已保存的密码")).style(settings_muted_text_style));
            }
            for site in data.logins.keys() {
                let mut line = row![text(site.as_str()).width(Length::Fill)]
                    .spacing(8)
                    .align_y(Alignment::Center);
                if state.confirm_remove.as_ref() == Some(site) {
                    line = line.push(control("取消", Action::CancelForget)).push(action(
                        i18n.__("确认删除"),
                        Some(Event::Library(Action::Forget(site.clone()))),
                        danger_action_btn_style,
                    ));
                } else {
                    line = line.push(control("删除", Action::Confirm(site.clone())));
                }
                body = body.push(container(line).padding(12).style(settings_panel_style));
            }
        }
    } else {
        let field = |label, value: &str, change: fn(String) -> Action| {
            text_input(i18n.__(label), value)
                .on_input(move |s| message(Event::Library(change(s))))
                .padding(SETTINGS_CONTROL_PADDING)
                .size(SETTINGS_CONTROL_TEXT_SIZE)
                .style(settings_text_input_style)
        };
        if let Some(data) = &state.data {
            let items = &data.bookmarks;
            body = body
                .push(field("网址", &state.url, Action::Url))
                .push(
                    row![
                        field("名称", &state.name, Action::Name),
                        field("一级文件夹（可选）", &state.folder, Action::Folder)
                    ]
                    .spacing(8),
                )
                .push(
                    row![
                        action(
                            i18n.__("保存收藏"),
                            (!state.url.trim().is_empty()).then_some(Event::Library(Action::Save)),
                            primary_action_btn_style
                        ),
                        control("取消", Action::Cancel)
                    ]
                    .spacing(8),
                )
                .push(settings_divider())
                .push(field("搜索收藏夹", &state.query, Action::Search));
            let query = state.query.trim().to_lowercase();
            let mut folder = None;
            for item in items {
                if ![&item.name, &item.url, &item.folder]
                    .iter()
                    .any(|s| s.to_lowercase().contains(&query))
                {
                    continue;
                }
                if folder != Some(&item.folder) {
                    folder = Some(&item.folder);
                    body = body.push(
                        text(if item.folder.is_empty() {
                            i18n.__("未分类")
                        } else {
                            item.folder.as_str()
                        })
                        .font(semibold()),
                    );
                }
                let link = button(
                    column![
                        text(&item.name).size(14),
                        text(&item.url).size(12).style(settings_muted_text_style)
                    ]
                    .spacing(4),
                )
                .width(Length::Fill)
                .padding(10)
                .style(rounded_action_btn_style)
                .on_press(message(Event::Library(Action::Open(item.url.clone()))));
                body = body.push(
                    row![
                        link,
                        icon_action(
                            Icon::Pencil,
                            i18n.__("编辑"),
                            Some(Event::Library(Action::Edit(item.url.clone())))
                        ),
                        icon_action(
                            Icon::X,
                            i18n.__("移除收藏"),
                            Some(Event::Library(Action::Remove(item.url.clone())))
                        )
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                );
            }
            if folder.is_none() {
                body = body.push(
                    text(i18n.__(if items.is_empty() {
                        "暂无收藏"
                    } else {
                        "没有匹配的收藏"
                    }))
                    .style(settings_muted_text_style),
                );
            }
        } else {
            body = body.push(text(i18n.__("无法读取收藏夹")));
        }
    }
    let list = scrollable(container(body).padding([0, 7]).width(Length::Fill))
        .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4)))
        .height(Length::Fill);
    container(container(list).width(Length::Fill).max_width(780).height(Length::Fill).padding(24))
        .center_x(Length::Fill)
        .height(Length::Fill)
        .into()
}
