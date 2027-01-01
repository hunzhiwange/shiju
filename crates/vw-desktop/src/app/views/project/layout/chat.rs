use crate::app::components::{chat_panel, input_panel};
use crate::app::{App, Message};
use desktop_chat_view::panel::PanelPhase;

#[path = "dance_stage.rs"]
mod dance_stage;
#[path = "speed.rs"]
mod speed;
#[path = "ttplayer.rs"]
mod ttplayer;
#[path = "qq2009/mod.rs"]
mod qq2009;
#[path = "wechat.rs"]
mod wechat;
#[path = "tactical/mod.rs"]
mod tactical;
#[path = "dota1.rs"]
mod dota1;
#[path = "dota2.rs"]
mod dota2;

pub(super) fn project_chat_area(
    app: &App,
    radius: f32,
    padding: f32,
) -> iced::Element<'_, Message> {
    if let Some(path) = app.navigation_tabs.project_path.as_deref()
        && app.navigation_tabs.active_group().is_some()
        && !app
            .navigation_tabs
            .active_tab_id
            .as_deref()
            .is_some_and(|id| id.strip_prefix("project_") == Some(path))
        && (app.main_tabs.active_chat.is_some()
            || (app.session_state.active_session_id.is_none()
                && app.session_state.parked_project_tab_sessions.contains_key(path)))
    {
        return crate::app::resource_tabs::chat::project_view(app, path);
    }
    chat_area(app, radius, padding)
}

pub fn chat_area(app: &App, radius: f32, padding: f32) -> iced::Element<'_, Message> {
    chat_surface(
        app,
        move |classic| {
            if classic { chat_panel::view_without_header(app) } else { chat_panel::view(app) }
        },
        input_panel::ComposerPane::active(app),
        radius,
        padding,
    )
}

pub(crate) fn chat_surface<'a>(
    app: &'a App,
    render: impl Fn(bool) -> iced::Element<'a, Message> + 'a,
    pane: input_panel::ComposerPane<'a>,
    radius: f32,
    padding: f32,
) -> iced::Element<'a, Message> {
    use crate::app::components::top_bar::{ChatLayout, chat_layout, xp_classic};
    type Window<'a> = fn(
        &'a App,
        iced::Element<'a, Message>,
        input_panel::ComposerPane<'a>,
        iced::Size,
    ) -> iced::Element<'a, Message>;
    let window: Option<Window<'a>> = match chat_layout(app) {
        ChatLayout::Speed | ChatLayout::Pursuit => Some(speed::window),
        ChatLayout::Tactical | ChatLayout::CounterStrike | ChatLayout::AvaWarfare => {
            Some(tactical::window)
        }
        ChatLayout::Dota1 => Some(dota1::window),
        ChatLayout::Dota2 => Some(dota2::window),
        ChatLayout::Ttplayer => Some(ttplayer::window),
        ChatLayout::Qq2009 => Some(qq2009::window),
        ChatLayout::Wechat => return wechat::window(app, render(false), pane),
        ChatLayout::XpClassic => Some(xp_classic::window),
        ChatLayout::Standard => None,
    };
    if let Some(window) = window {
        return iced::widget::responsive(move |size| window(app, render(true), pane, size)).into();
    }
    use crate::app::components::top_bar;
    // The window already paints the panoramic wallpaper at its native aspect ratio.
    // Only the animated foreground belongs to the chat viewport.
    if top_bar::is_panoramic_theme(app)
        && let Some(timing) = top_bar::dance_beat(app)
    {
        let sheets = desktop_theme::dance_sheets(app.appearance.active_theme_skin.as_ref(), false);
        return iced::widget::responsive(move |size| {
            let chat = standard_chat(app, render(false), pane, radius, padding);
            dance_stage::frame(chat, size, timing, &sheets)
        })
        .into();
    }
    standard_chat(app, render(false), pane, radius, padding)
}

fn standard_chat<'a>(
    app: &'a App,
    body: iced::Element<'a, Message>,
    pane: input_panel::ComposerPane<'a>,
    radius: f32,
    padding: f32,
) -> iced::Element<'a, Message> {
    let skin = app.appearance.active_theme_skin.as_ref();
    let panoramic = crate::app::components::top_bar::is_panoramic_theme(app);
    let empty_body_bg = (!panoramic && pane.phase == PanelPhase::Empty)
        .then(|| skin.and_then(|skin| skin.chat_body_path.as_deref()))
        .flatten();
    let mut chrome =
        crate::app::theme_catalog::resolve_chrome_style_from_skin(skin, &app.appearance.app_theme);
    if panoramic {
        let is_dark = app.appearance.app_theme.extended_palette().is_dark;
        let active_classic = crate::app::components::top_bar::classic_theme_chrome(app);
        let veil = if is_dark {
            if let Some(classic) = active_classic.filter(|c| c.is_dark()) {
                let (r, g, b) = classic.chat_veil_rgb();
                let alpha = if pane.phase == PanelPhase::Empty { 0.12 } else { 0.32 };
                iced::Color::from_rgba8(r, g, b, alpha)
            } else {
                iced::Color::from_rgba8(0x0b, 0x0e, 0x18, 0.86)
            }
        } else {
            let (r, g, b) = active_classic
                .filter(|c| !c.is_dark())
                .map_or((0xf6, 0xfa, 0xff), |c| c.chat_veil_rgb());
            let alpha = if pane.phase == PanelPhase::Empty { 0.14 } else { 0.42 };
            iced::Color::from_rgba8(r, g, b, alpha)
        };
        chrome.panel_bg = Some(veil);
    } else if empty_body_bg.is_some() {
        let is_dark = app.appearance.app_theme.extended_palette().is_dark;
        let base = chrome.panel_bg.unwrap_or_else(|| {
            crate::app::theme_catalog::panel_surface_color(
                &app.appearance.app_theme,
                if is_dark { 0.86 } else { 0.16 },
            )
        });
        let alpha = if is_dark { base.a.clamp(0.80, 0.92) } else { 0.16 };
        chrome.panel_bg = Some(iced::Color { a: alpha, ..base });
    }
    // Fit the scene to the conversation viewport, excluding the sidebar and composer.
    let scene_skin = skin.filter(|s| panoramic && s.chat_body_path.is_some());
    let body = if let Some(skin) = scene_skin {
        let fit = crate::app::theme_catalog::PanelImageFit::parse(
            skin.chrome.chat_body_image_fit.as_deref(),
        )
        .unwrap_or_default();
        let mut veil = app.appearance.app_theme.palette().background;
        chrome.panel_bg = Some(veil);
        veil.a = if pane.phase == PanelPhase::Empty {
            if matches!(app.appearance.active_custom_theme_id.as_deref(), Some("fei-penta" | "fei-penta-dark")) {
                0.0
            } else if app.appearance.app_theme.extended_palette().is_dark {
                0.28
            } else {
                0.06
            }
        } else {
            f32::from(skin.chrome.chat_body_alpha.unwrap_or(190)) / 255.0
        };
        let transcript = iced::widget::container(body)
            .width(iced::Length::Fill)
            .height(iced::Length::Fill)
            .style(move |_| iced::widget::container::Style {
                background: Some(veil.into()),
                ..Default::default()
            });
        crate::app::theme_catalog::with_panel_background(
            transcript.into(),
            skin.chat_body_path.as_deref(),
            fit,
        )
    } else {
        body
    };
    let composer = iced::widget::responsive(move |size| {
        input_panel::view_for_pane(app, size.width, pane)
    })
    .height(iced::Length::Shrink);
    let input = match crate::app::components::top_bar::composer_edge(app) {
        Some(edge) => iced::widget::column![edge, composer].spacing(4).into(),
        None => composer.into(),
    };
    let empty = scene_skin.is_none() && pane.phase == PanelPhase::Empty;
    let area = if let Some(xp) = crate::app::components::top_bar::xp_bliss::Surfaces::active(app) {
        xp.conversation(body, input, chrome.panel_bg, padding, empty)
    } else {
        desktop_workspace::views::project::layout::chat::chat_area(
            body,
            input,
            app.navigation_mode.workspace_mode == crate::app::state::WorkspaceMode::Work,
            chrome,
            empty,
            radius,
            padding,
        )
    };
    if let Some(path) = empty_body_bg {
        let fit = skin
            .and_then(|skin| {
                crate::app::theme_catalog::PanelImageFit::parse(
                    skin.chrome.chat_body_image_fit.as_deref(),
                )
                .ok()
            })
            .unwrap_or_default();
        return crate::app::theme_catalog::with_panel_background(area, Some(path), fit);
    }
    area
}
