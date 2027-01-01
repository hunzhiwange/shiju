use super::{App, Message};
pub(crate) use desktop_navigation::status_bar::STATUS_BAR_HEIGHT;
use iced::Element;

#[cfg(not(target_arch = "wasm32"))]
#[path = "app_update_ring.rs"]
mod app_update_ring;
#[cfg(not(target_arch = "wasm32"))]
pub(super) use app_update_ring::with_install_confirmation;

pub(super) fn status_bar(app: &App) -> Element<'_, Message> {
    let classic_chrome = crate::app::components::top_bar::classic_theme_chrome(app);
    #[cfg(not(target_arch = "wasm32"))]
    let lsp_content = {
        let (tabs, active) = crate::app::message::preview::tab::documents(app);
        desktop_editor::status_bar::lsp_content(
            active,
            tabs,
            &app.preview_state.lsp_progress,
            app.spinner_frame,
            app.general_settings.desktop_locale,
            crate::app::i18n::editor::lsp_status(app),
        )
    };
    #[cfg(target_arch = "wasm32")]
    let lsp_content = iced::widget::Space::new().into();
    let notification = desktop_navigation::status_bar::notification_button_with_glass(
        app.notification_state.notifications.len(),
        classic_chrome.is_none().then_some(&app.appearance.glass_tokens),
    )
    .map(|_| {
        Message::Notification(Box::new(crate::app::message::NotificationMessage::ToggleExpanded))
    });
    #[cfg(not(target_arch = "wasm32"))]
    let update = app_update_ring::view(app);
    #[cfg(target_arch = "wasm32")]
    let update = None;

    let account = if desktop_ui_controls::shiju_cloud_enabled() {
        crate::app::components::account_status::view(app)
    } else {
        iced::widget::Space::new().into()
    };
    let quota = desktop_ui_controls::shiju_cloud_enabled()
        .then(|| crate::app::components::account_status::monthly_quota(app))
        .flatten();

    if let Some(chrome) = classic_chrome {
        return classic_taskbar(
            chrome,
            account,
            quota,
            update,
            lsp_content,
            #[cfg(not(target_arch = "wasm32"))]
            terminal_toggle_button(app),
            notification,
        );
    }

    desktop_navigation::status_bar::view_with_glass(
        account,
        quota,
        update,
        lsp_content,
        #[cfg(not(target_arch = "wasm32"))]
        terminal_toggle_button(app),
        notification,
        Some(&app.appearance.glass_tokens),
    )
}

fn classic_taskbar<'a>(
    chrome: crate::app::components::top_bar::ClassicThemeChrome,
    account: Element<'a, Message>,
    quota: Option<Element<'a, Message>>,
    update: Option<Element<'a, Message>>,
    lsp_content: Element<'a, Message>,
    #[cfg(not(target_arch = "wasm32"))] project_terminal: Element<'a, Message>,
    notification: Element<'a, Message>,
) -> Element<'a, Message> {
    use iced::widget::{Space, container, row};
    use iced::{Alignment, Background, Border, Color, Degrees, Gradient, Length, Padding, Theme};

    let spec = chrome.taskbar_spec();
    let classic_gray = chrome == crate::app::components::top_bar::ClassicThemeChrome::WindowsXpClassicLight;

    let start_zone = container(account)
        .height(Length::Fill)
        .padding(Padding { top: 0.0, right: 12.0, bottom: 0.0, left: 8.0 })
        .align_y(iced::alignment::Vertical::Center)
        .style(move |_theme: &Theme| spec.start_style());
    let start_zone = if classic_gray {
        container(start_zone)
            .height(Length::Fill)
            .padding(Padding { top: 0.0, right: 1.0, bottom: 1.0, left: 0.0 })
            .style(|_| container::Style {
                background: Some(Background::Color(Color::from_rgb8(64, 64, 64))),
                ..Default::default()
            })
    } else {
        start_zone
    };

    #[cfg(not(target_arch = "wasm32"))]
    let tray_items = row![project_terminal, notification].align_y(Alignment::Center).spacing(6);
    #[cfg(target_arch = "wasm32")]
    let tray_items = row![notification].align_y(Alignment::Center).spacing(6);

    let system_tray = container(tray_items)
        .height(Length::Fill)
        .padding(Padding { top: 0.0, right: 10.0, bottom: 0.0, left: 10.0 })
        .align_y(iced::alignment::Vertical::Center)
        .style(move |_theme: &Theme| spec.tray_style());
    let system_tray = if classic_gray {
        container(system_tray)
            .height(Length::Fill)
            .padding(Padding { top: 0.0, right: 1.0, bottom: 1.0, left: 0.0 })
            .style(|_| container::Style {
                background: Some(Background::Color(Color::WHITE)),
                ..Default::default()
            })
    } else {
        system_tray
    };

    let show_desktop_peek: Option<Element<'a, Message>> =
        spec.show_desktop_peek.map(|(top, bot, border)| {
            container(Space::new().width(Length::Fixed(10.0)).height(Length::Fill))
                .width(Length::Fixed(10.0))
                .height(Length::Fill)
                .style(move |_theme: &Theme| container::Style {
                    background: Some(Background::Gradient(Gradient::Linear(
                        iced::gradient::Linear::new(Degrees(180.0))
                            .add_stop(0.0, top)
                            .add_stop(1.0, bot),
                    ))),
                    border: Border { width: 1.0, color: border, radius: 0.0.into() },
                    ..Default::default()
                })
                .into()
        });

    #[cfg(target_arch = "wasm32")]
    let _ = lsp_content;
    let middle = row![].extend(quota).extend(update).align_y(Alignment::Center).spacing(10);
    #[cfg(not(target_arch = "wasm32"))]
    let middle = middle.push(lsp_content);

    let bar_row = row![
        start_zone,
        container(middle)
            .height(Length::Fill)
            .padding(Padding { top: 0.0, right: 8.0, bottom: 0.0, left: 8.0 })
            .align_y(iced::alignment::Vertical::Center),
        Space::new().width(Length::Fill),
        system_tray,
    ]
    .extend(show_desktop_peek)
    .width(Length::Fill)
    .height(Length::Fill)
    .align_y(Alignment::Center);

    let bar = container(bar_row)
        .width(Length::Fill)
        .height(Length::Fixed(STATUS_BAR_HEIGHT))
        .style(move |_theme: &Theme| spec.bar_style());

    let light_bar = spec.bar_text.r + spec.bar_text.g + spec.bar_text.b < 1.5;
    let taskbar_theme = Theme::custom(
        spec.theme_name,
        iced::theme::Palette {
            background: spec.theme_bg,
            text: spec.bar_text,
            primary: spec.theme_primary,
            success: if light_bar {
                Color::from_rgb8(0x1e, 0x6b, 0x34)
            } else {
                Color::from_rgb8(0x5b, 0xd4, 0x4e)
            },
            warning: if light_bar {
                Color::from_rgb8(0x9c, 0x57, 0x00)
            } else {
                Color::from_rgb8(0xff, 0xd2, 0x4c)
            },
            danger: if light_bar {
                Color::from_rgb8(0xa8, 0x1c, 0x1c)
            } else {
                Color::from_rgb8(0xff, 0x7a, 0x5c)
            },
        },
    );
    iced::widget::themer(Some(taskbar_theme), bar).into()
}

#[cfg(not(target_arch = "wasm32"))]
fn terminal_toggle_button(app: &App) -> Element<'static, Message> {
    use crate::app::{cli_workbench, i18n::I18n, message::ViewMessage, project_switcher};
    use desktop_assets::assets::Icon;
    use desktop_navigation::components::top_bar::widgets::icon_toggle_button_opt;
    use iced::widget::tooltip::Position;

    icon_toggle_button_opt(
        Icon::Terminal,
        I18n::new(app.general_settings.desktop_locale).__("切换终端"),
        Position::Top,
        cli_workbench::terminal_dock_visible(app),
        project_switcher::surface_idle(app)
            .then_some(Message::View(Box::new(ViewMessage::ToggleTerminalPanel))),
    )
}

#[cfg(test)]
#[path = "app_view_status_tests.rs"]
mod app_view_status_tests;
