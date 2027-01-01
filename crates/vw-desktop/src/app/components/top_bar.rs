pub(crate) mod classic_chrome;
mod ava;
mod controls;
mod counter_strike;
mod dance;
mod street;
pub(crate) use dance::dancer;
mod dota;
mod kpl;
mod drag;
mod external;
mod gateway;
pub(super) mod mapping;
pub(crate) mod menu_actions;
pub(crate) mod menus;
mod racing;
mod ttplayer;
mod workspace_mode;
pub(crate) mod xp_classic;
pub(crate) mod xp_bliss;

use crate::app::{App, Message};
use iced::Element;

pub(crate) use classic_chrome::{ClassicThemeChrome, classic_theme_chrome};
pub use desktop_navigation::components::top_bar::TOP_BAR_HEIGHT;

type StripRenderer = fn(&App, ClassicThemeChrome) -> Element<'static, Message>;

struct ThemeStrip {
    height: f32,
    interval_ms: u64,
    render: StripRenderer,
    composer_edge: Option<fn(ClassicThemeChrome) -> Element<'static, Message>>,
}

fn theme_strip(app: &App, chrome: ClassicThemeChrome) -> Option<ThemeStrip> {
    let (height, render): (f32, StripRenderer) =
        if dance::active(chrome) {
            return Some(ThemeStrip {
                height: dance::height(chrome),
                interval_ms: dance::FRAME_MS,
                render: dance::panel,
                composer_edge: Some(dance::composer_edge),
            });
        } else if ttplayer::active(app) {
            return Some(ThemeStrip {
                height: ttplayer::HEIGHT,
                interval_ms: ttplayer::FRAME_MS,
                render: ttplayer::panel,
                composer_edge: None,
            });
        } else if racing::active(app) {
            (racing::HEIGHT, |_, chrome| racing::panel(chrome))
        } else if matches!(chrome, ClassicThemeChrome::HonorOfKingsLight | ClassicThemeChrome::HonorOfKingsDark) {
            (kpl::HEIGHT, kpl::panel)
        } else if dota::active(app) {
            (dota::HEIGHT, dota::panel)
        } else if ava::active(app) {
            (ava::HEIGHT, ava::panel)
        } else if counter_strike::active(app) {
            (counter_strike::HEIGHT, counter_strike::panel)
        } else {
            return None;
        };
    Some(ThemeStrip { height, interval_ms: 1000, render, composer_edge: None })
}

pub(crate) fn dance_beat(app: &App) -> Option<(usize, usize)> {
    dance::stage_beat(classic_theme_chrome(app)?)
}

pub(crate) fn composer_edge(app: &App) -> Option<Element<'static, Message>> {
    let chrome = classic_theme_chrome(app)?;
    if matches!(chrome, ClassicThemeChrome::AuditionLight | ClassicThemeChrome::AuditionDark) {
        let (beat, frame) = dance::choreography(chrono::Utc::now().timestamp_millis());
        return Some(street::stage(app, beat / 8 * dance::FRAMES + frame));
    }
    let render = theme_strip(app, chrome)?.composer_edge?;
    Some(render(chrome))
}

pub(crate) fn height(app: &App) -> f32 {
    toolbar_height(app) + match classic_theme_chrome(app) {
        Some(ClassicThemeChrome::WindowsXpClassicLight) => xp_classic::MENU_HEIGHT,
        Some(chrome) => theme_strip(app, chrome).map_or(0.0, |strip| strip.height),
        None => 0.0,
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn clock_subscription(app: &App) -> iced::Subscription<Message> {
    if app.main_window_focused
        && let Some(strip) = classic_theme_chrome(app).and_then(|chrome| theme_strip(app, chrome))
    {
        iced::time::every(std::time::Duration::from_millis(strip.interval_ms)).map(|_| Message::None)
    } else {
        iced::Subscription::none()
    }
}

fn toolbar_height(_app: &App) -> f32 {
    #[cfg(windows)]
    {
        let caption = _app.windows_title_bar;
        caption.top + TOP_BAR_HEIGHT.max(caption.button_height)
    }
    #[cfg(not(windows))]
    TOP_BAR_HEIGHT
}

#[cfg(windows)]
pub(crate) fn windows_caption_insets(app: &App) -> iced::Padding {
    iced::Padding::new(0.0).top(app.windows_title_bar.top).right(app.windows_title_bar.right)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChatLayout {
    Standard,
    Speed,
    Pursuit,
    Tactical,
    CounterStrike,
    AvaWarfare,
    Dota1,
    Dota2,
    Qq2009,
    Ttplayer,
    Wechat,
    XpClassic,
}

pub(crate) fn chat_layout(app: &App) -> ChatLayout {
    use ClassicThemeChrome::*;
    match classic_theme_chrome(app) {
        Some(NeedForSpeedLight | NeedForSpeedDark) => ChatLayout::Pursuit,
        Some(QqSpeedLight | QqSpeedDark) => ChatLayout::Speed,
        Some(CrossfireLight | CrossfireDark) => ChatLayout::Tactical,
        Some(CounterStrikeLight | CounterStrikeDark) => ChatLayout::CounterStrike,
        Some(AvaWarfareLight | AvaWarfareDark) => ChatLayout::AvaWarfare,
        Some(Dota1AncientsLight | Dota1AncientsDark) => ChatLayout::Dota1,
        Some(Dota2MapLight | Dota2MapDark) => ChatLayout::Dota2,
        Some(TtplayerClassicLight | TtplayerClassicDark) => ChatLayout::Ttplayer,
        Some(Qq2009Light | Qq2009Dark) => ChatLayout::Qq2009,
        Some(WechatLight | WechatDark) => ChatLayout::Wechat,
        Some(WindowsXpClassicLight) => ChatLayout::XpClassic,
        _ => ChatLayout::Standard,
    }
}

pub(crate) fn is_panoramic_theme(app: &App) -> bool {
    app.appearance
        .active_custom_theme_id
        .as_deref()
        .is_some_and(classic_chrome::is_panoramic_theme_id)
        && app.appearance.visual_quality_mode != config_ui::VisualQualityMode::ReducedTransparency
}

pub(crate) fn navigation_glass_tokens(app: &App) -> Option<&desktop_theme::ResolvedGlassTokens> {
    let shiju_light_nav_override = app.appearance.active_custom_theme_id.as_deref()
        == Some(desktop_theme::SHIJU_THEME_ID)
        && !app.appearance.app_theme.extended_palette().is_dark;
    (!shiju_light_nav_override).then_some(&app.appearance.glass_tokens)
}

pub(super) fn top_bar_glass_tokens(app: &App) -> Option<&desktop_theme::ResolvedGlassTokens> {
    if classic_theme_chrome(app).is_some() { None } else { navigation_glass_tokens(app) }
}

fn classic_titlebar_style(chrome: ClassicThemeChrome) -> iced::widget::container::Style {
    chrome.titlebar_style()
}

pub fn view(app: &App) -> Element<'_, Message> {
    let file_menu = menus::file_menu(app);
    let edit_menu = menus::edit_menu(app);
    let view_menu = menus::view_menu(app);
    let help_menu = menus::help_menu(app);
    let settings =
        controls::settings_button(crate::app::i18n::I18n::new(app.general_settings.desktop_locale));
    #[cfg(not(target_arch = "wasm32"))]
    let open_external_module = iced::widget::row![
        crate::app::views::mobile::phone_mode_button(
            crate::app::state::LayoutMode::Desktop,
            app.general_settings.desktop_locale
        ),
        external::open_external_module(app),
    ]
    .spacing(4)
    .align_y(iced::Alignment::Center)
    .into();
    #[cfg(target_arch = "wasm32")]
    let open_external_module = external::open_external_module(app);
    let gateway_services = gateway::gateway_services_module(app);
    let project_view_tools = controls::project_view_tools(app);
    let traffic_light_spacer = drag::traffic_light_spacer();
    let workspace_mode = workspace_mode::selector(app);
    #[cfg(windows)]
    let caption_insets = windows_caption_insets(app);
    #[cfg(not(windows))]
    let caption_insets = iced::Padding::ZERO;

    let sections = desktop_navigation::components::top_bar::Sections {
        traffic_light_spacer,
        workspace_mode,
        file_menu,
        edit_menu,
        view_menu,
        help_menu,
        left_drag_spacer: drag::drag_spacer(),
        page_history: if ttplayer::active(app) {
            iced::widget::Space::new().into()
        } else {
            crate::app::page_history::controls(app)
        },
        right_drag_spacer: drag::drag_spacer(),
        open_external_module,
        gateway_services,
        project_view_tools,
        settings,
    };

    if let Some(chrome) = classic_theme_chrome(app) {
        if chrome == ClassicThemeChrome::WindowsXpClassicLight {
            return xp_classic::toolbar(app, sections, toolbar_height(app), caption_insets);
        }
        let toolbar = desktop_navigation::components::top_bar::toolbar_with_container_style(
            sections,
            toolbar_height(app),
            caption_insets,
            move |_| classic_titlebar_style(chrome),
        );
        return if let Some(strip) = theme_strip(app, chrome) {
            iced::widget::column![toolbar, (strip.render)(app, chrome)].into()
        } else {
            toolbar
        };
    }

    desktop_navigation::components::top_bar::toolbar_with_glass(
        sections,
        height(app),
        caption_insets,
        top_bar_glass_tokens(app),
    )
}
