pub mod library;
use std::time::Duration;

use gateway_desktop_settings::FileManagerAction;
use config_ui::DesktopLocale;
use desktop_assets::assets::Icon;
use desktop_i18n::I18n;
use desktop_ui_controls::system_settings_common::{
    SETTINGS_CONTROL_PADDING, SETTINGS_CONTROL_TEXT_SIZE, danger_action_btn_style,
    rounded_action_btn_style, settings_divider, settings_muted_text_style, settings_panel_style,
    settings_text_input_style,
};
use desktop_ui_controls::tooltip::tooltip_dark_style;
use desktop_web_runtime::work_browser::browser_icon;
use iced::widget::scrollable::{Direction, Scrollbar};
use iced::widget::{button, column, container, row, scrollable, text, text_input, tooltip};
use iced::{Alignment, Element, Font, Length, Subscription, Task, Theme, font::Weight};
use webview_storage::downloads::{DownloadRecord, download_directory, read_history, remove_records};

use crate::app::message::ViewMessage;
use crate::app::{App, AppTab, Message, Screen, state::ToastKind};

pub(crate) const TAB_ID: &str = "webview-downloads";

#[derive(Default)]
pub(crate) struct State {
    library: library::Library,
    query: String,
    reading: bool,
    editing: bool,
    reload_pending: bool,
    confirm_clear: bool,
    records: Option<Result<Vec<DownloadRow>, ()>>,
}

impl State {
    fn rows(&self) -> &[DownloadRow] {
        self.records.as_ref().and_then(|records| records.as_ref().ok()).map_or(&[], Vec::as_slice)
    }

    fn record(&self, id: &str) -> Option<&DownloadRecord> {
        self.rows().iter().find(|row| row.record.id == id).map(|row| &row.record)
    }
}

#[derive(Debug, Clone)]
pub struct DownloadRow {
    record: DownloadRecord,
    available: bool,
}

#[derive(Debug, Clone)]
pub enum Event {
    OpenPasswords,
    OpenBookmarks,
    Bookmark(String, String),
    Library(library::Action),
    Refresh,
    Loaded(Result<Vec<DownloadRow>, ()>),
    Search(String),
    OpenFolder,
    Open(String),
    Reveal(String),
    Copy(String),
    Copied,
    Remove(String),
    AskClear,
    CancelClear,
    Clear,
    Edited(bool),
    OpenFailed(&'static str),
}

fn message(event: Event) -> Message {
    Message::View(Box::new(ViewMessage::WebviewDownloads(event)))
}

pub(crate) fn open(app: &mut App) -> Task<Message> {
    open_tab(app, TAB_ID, "下载记录", Screen::WebviewDownloads)
}

fn open_tab(app: &mut App, id: &str, title: &str, screen: Screen) -> Task<Message> {
    if !app.navigation_tabs.open_tabs.iter().any(|tab| tab.id == id) {
        let i18n = I18n::new(app.general_settings.desktop_locale);
        app.navigation_tabs.open_tabs.push(AppTab {
            id: id.to_owned(),
            title: i18n.__(title).to_owned(),
            screen,
            project_path: None,
        });
    }
    app.navigation_panels.show_system_settings = false;
    let select = crate::app::message::view::panel::tabs::update(
        app,
        ViewMessage::TabSelected(id.to_owned()),
    );
    let hide = super::hide_embedded_webviews(app);
    Task::batch([select, hide])
}

pub(crate) fn subscription(app: &App) -> Subscription<Message> {
    if crate::app::resource_tabs::apps::content_screen(app) == Screen::WebviewDownloads {
        iced::time::every(Duration::from_secs(2)).map(|_| message(Event::Refresh))
    } else {
        Subscription::none()
    }
}

pub(crate) fn update(app: &mut App, event: Event) -> Task<Message> {
    let visible = crate::app::resource_tabs::apps::content_screen(app) == Screen::WebviewDownloads;
    let state = &mut app.webview_downloads;
    match event {
        Event::OpenBookmarks => return library::open_page(app, false),
        Event::OpenPasswords => return library::open_page(app, true),
        Event::Bookmark(url, name) => return library::bookmark(app, url, name),
        Event::Library(action) => return library::update(app, action),
        Event::Refresh
            if !state.reading
                && !state.editing
                && visible =>
        {
            state.reading = true;
            return Task::perform(
                async {
                    tokio::task::spawn_blocking(|| {
                        read_history()
                            .map(|records| {
                                records
                                    .into_iter()
                                    .map(|record| {
                                        let available = record.available();
                                        DownloadRow { record, available }
                                    })
                                    .collect()
                            })
                            .map_err(|_| ())
                    })
                    .await
                    .unwrap_or(Err(()))
                },
                |result| message(Event::Loaded(result)),
            );
        }
        Event::Refresh => {}
        Event::Loaded(records) => {
            state.reading = false;
            if std::mem::take(&mut state.reload_pending) {
                return update(app, Event::Refresh);
            }
            if !state.editing {
                state.records = Some(records);
                if state.rows().is_empty() {
                    state.confirm_clear = false;
                }
            }
        }
        Event::Search(query) => state.query = query,
        Event::OpenFolder => {
            return open_location(download_directory(), FileManagerAction::OpenDirectory, "无法打开下载文件夹");
        }
        Event::Open(id) => {
            let path = state.record(&id).and_then(DownloadRecord::saved_path);
            return open_location(path.map(ToOwned::to_owned), FileManagerAction::OpenFile, "无法打开文件");
        }
        Event::Reveal(id) => {
            let path = state.record(&id).and_then(DownloadRecord::saved_path);
            return open_location(path.map(ToOwned::to_owned), FileManagerAction::Reveal, "无法在文件夹中显示文件");
        }
        Event::Copy(id) => {
            if let Some(link) = state.record(&id).and_then(DownloadRecord::link) {
                return iced::clipboard::write(link.to_owned())
                    .chain(Task::done(message(Event::Copied)));
            }
        }
        Event::Copied => {
            return app.show_localized_toast(ToastKind::Success, "已复制下载链接", vec![]);
        }
        Event::AskClear => state.confirm_clear = !state.rows().is_empty() && !state.editing,
        Event::CancelClear => state.confirm_clear = false,
        Event::Clear if state.confirm_clear && !state.editing => {
            let ids = state.rows().iter().map(|row| row.record.id.clone()).collect();
            state.confirm_clear = false;
            return edit(state, ids);
        }
        Event::Remove(id) if !state.editing && state.record(&id).is_some() => {
            return edit(state, vec![id]);
        }
        Event::Clear | Event::Remove(_) => {}
        Event::Edited(success) => {
            state.editing = false;
            state.reload_pending = state.reading;
            let toast = if success {
                app.show_localized_toast(ToastKind::Success, "已更新下载记录", vec![])
            } else {
                app.show_localized_toast(ToastKind::Error, "无法移除下载记录", vec![])
            };
            return Task::batch([toast, update(app, Event::Refresh)]);
        }
        Event::OpenFailed(label) => {
            return app.show_localized_toast(ToastKind::Error, label, vec![]);
        }
    }
    Task::none()
}

fn edit(state: &mut State, ids: Vec<String>) -> Task<Message> {
    state.editing = true;
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || remove_records(&ids))
                .await
                .is_ok_and(|result| result.is_ok())
        },
        |success| message(Event::Edited(success)),
    )
}

fn open_location(
    path: Option<std::path::PathBuf>,
    target: FileManagerAction,
    failure: &'static str,
) -> Task<Message> {
    let endpoint = crate::app::config::gateway_client_endpoint();
    Task::perform(
        async move {
            let Some(path) = path.as_deref().and_then(std::path::Path::to_str) else { return false };
            desktop_config::config_file_manager::open_gateway_path(&endpoint, path, target).await.is_ok()
        },
        move |opened| {
            if opened { Message::None } else { message(Event::OpenFailed(failure)) }
        },
    )
}

pub(crate) fn view(app: &App) -> Element<'_, Message> {
    let state = &app.webview_downloads;
    let locale = app.general_settings.desktop_locale;
    let i18n = I18n::new(locale);
    let header = row![
        text(i18n.__("下载记录")).size(22).font(semibold()).width(Length::Fill),
        icon_action(Icon::FolderOpen, i18n.__("打开下载文件夹"), Some(Event::OpenFolder)),
        action(
            i18n.__("清除全部"),
            (!state.rows().is_empty() && !state.editing).then_some(Event::AskClear),
            rounded_action_btn_style,
        ),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    let search = text_input(i18n.__("搜索下载记录"), &state.query)
        .on_input(|query| message(Event::Search(query)))
        .padding(SETTINGS_CONTROL_PADDING)
        .size(SETTINGS_CONTROL_TEXT_SIZE)
        .style(settings_text_input_style);

    let mut list = column![].spacing(18);
    let notice = match &state.records {
        None => Some("加载中"),
        Some(Err(())) => Some("无法读取下载记录"),
        Some(Ok(records)) if records.is_empty() => Some("暂无下载记录"),
        Some(Ok(records)) => {
            let query = state.query.trim().to_lowercase();
            let today = chrono::Local::now().date_naive();
            let mut days = Vec::new();
            for item in records {
                let name = item.record.name.as_deref().unwrap_or_else(|| i18n.__("未知文件"));
                if !name.to_lowercase().contains(&query)
                    && !item.record.origin.as_deref().is_some_and(|origin| origin.contains(&query))
                {
                    continue;
                }
                let time =
                    chrono::DateTime::from_timestamp_millis(item.record.finished_at_ms as i64)
                        .map(|time| time.with_timezone(&chrono::Local));
                let day = time.as_ref().map(chrono::DateTime::date_naive);
                if days.last().is_none_or(|(previous, _)| *previous != day) {
                    days.push((day, Vec::new()));
                }
                let (_, group) = days.last_mut().expect("download date group");
                if !group.is_empty() {
                    group.push(settings_divider());
                }
                group.push(download_row(i18n, name, item, time, state.editing));
            }
            if days.is_empty() {
                Some("没有匹配的下载记录")
            } else {
                for (day, rows) in days {
                    let title = match day {
                        Some(day) if day == today => i18n.__("今天").to_owned(),
                        Some(day) if locale == DesktopLocale::English => {
                            day.format("%B %-d, %Y").to_string()
                        }
                        Some(day) => day.format("%Y年%-m月%-d日").to_string(),
                        None => i18n.__("未知日期").to_owned(),
                    };
                    list = list.push(
                        column![
                            text(title).size(13).font(semibold()).style(settings_muted_text_style),
                            container(column(rows)).width(Length::Fill).style(settings_panel_style),
                        ]
                        .spacing(8),
                    );
                }
                None
            }
        }
    };
    if let Some(label) = notice {
        list = list.push(text(i18n.__(label)).size(13).style(settings_muted_text_style));
    }
    let list = scrollable(container(list).padding([0, 7]).width(Length::Fill))
        .direction(Direction::Vertical(Scrollbar::new().width(4).scroller_width(4)))
        .height(Length::Fill);
    let mut body = column![container(header).padding([0, 7])].spacing(14);
    if state.confirm_clear {
        let confirmation = row![
            column![
                text(i18n.__("清除全部下载记录？")).size(14).font(semibold()),
                text(i18n.__("已下载的文件会保留。")).size(12).style(settings_muted_text_style),
            ]
            .spacing(4)
            .width(Length::Fill),
            action(i18n.__("取消"), Some(Event::CancelClear), rounded_action_btn_style),
            action(i18n.__("清除全部"), Some(Event::Clear), danger_action_btn_style),
        ]
        .align_y(Alignment::Center)
        .spacing(8);
        body = body.push(
            container(container(confirmation).padding(10).style(settings_panel_style))
                .padding([0, 7])
                .width(Length::Fill),
        );
    }
    let page = container(body.push(container(search).padding([0, 7])).push(list))
        .width(Length::Fill)
        .max_width(780)
        .height(Length::Fill)
        .padding(24);
    container(page).center_x(Length::Fill).height(Length::Fill).into()
}

fn download_row<'a>(
    i18n: I18n,
    name: &'a str,
    item: &'a DownloadRow,
    time: Option<chrono::DateTime<chrono::Local>>,
    editing: bool,
) -> Element<'a, Message> {
    let label = if !item.record.success {
        "文件下载失败"
    } else if item.available {
        "下载完成"
    } else {
        "文件已移除"
    };
    let mut metadata = Vec::new();
    if let Some(time) = time {
        metadata.push(time.format("%H:%M").to_string());
    }
    metadata.push(i18n.__(label).to_owned());
    if let Some(origin) = &item.record.origin {
        metadata.push(origin.clone());
    }
    let file_name = text(name).size(14).font(semibold()).wrapping(text::Wrapping::WordOrGlyph);
    let id = &item.record.id;
    let display_name: Element<'a, Message> = if item.available {
        tooltip(
            button(file_name)
                .padding(0)
                .style(button::text)
                .on_press(message(Event::Open(id.clone()))),
            text(i18n.__("打开文件")).size(12),
            tooltip::Position::Top,
        )
        .gap(6)
        .style(tooltip_dark_style)
        .into()
    } else {
        file_name.style(settings_muted_text_style).into()
    };
    let can_copy = item.record.link().is_some();
    let content = row![
        container(browser_icon(Icon::File)).center_x(32).center_y(32),
        column![display_name, text(metadata.join(" · ")).size(12).style(settings_muted_text_style)]
            .spacing(4)
            .width(Length::Fill),
        row![
            icon_action(
                Icon::Link45Deg,
                i18n.__(if can_copy {
                    "复制下载链接"
                } else {
                    "没有可复制的下载链接"
                }),
                can_copy.then(|| Event::Copy(id.clone())),
            ),
            icon_action(
                Icon::FolderOpen,
                i18n.__(if cfg!(target_os = "macos") {
                    "在 Finder 中显示"
                } else {
                    "在文件夹中显示"
                }),
                item.available.then(|| Event::Reveal(id.clone())),
            ),
            icon_action(
                Icon::X,
                i18n.__("从下载记录中移除"),
                (!editing).then(|| Event::Remove(id.clone()))
            ),
        ]
        .spacing(5),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    container(content).width(Length::Fill).padding([10, 12]).into()
}

fn semibold() -> Font {
    Font { weight: Weight::Semibold, ..Font::DEFAULT }
}

fn action(
    label: &'static str,
    event: Option<Event>,
    style: fn(&Theme, button::Status) -> button::Style,
) -> Element<'static, Message> {
    button(text(label).size(12))
        .padding([8, 12])
        .style(style)
        .on_press_maybe(event.map(message))
        .into()
}

fn icon_action(icon: Icon, label: &'static str, event: Option<Event>) -> Element<'static, Message> {
    let control = button(browser_icon(icon))
        .width(32)
        .height(32)
        .padding(7)
        .style(rounded_action_btn_style)
        .on_press_maybe(event.map(message));
    tooltip(control, text(label).size(12), tooltip::Position::Top)
        .gap(6)
        .padding(6)
        .style(tooltip_dark_style)
        .into()
}
