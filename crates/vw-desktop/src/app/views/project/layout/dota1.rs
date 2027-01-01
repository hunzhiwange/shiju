use crate::app::components::{chat_panel, input_panel};
use crate::app::{App, Message, message::ViewMessage};
use config_ui::DesktopLocale;
use desktop_chat_view::panel::PanelPhase;
use iced::{
    Border, Color, ContentFit, Element, Length, Size,
    widget::{Space, button, column, container, image, responsive, row, stack, text},
};

const REPLAY: &str = "https://www.youtube.com/watch?v=vf5XkWUSvKY";

// Installed presets may still contain the old ice landscape. Keep the battle
// and the CH vs Nirvana.cn command panel independent of the gallery thumbnail.
static BATTLE: std::sync::LazyLock<image::Handle> = std::sync::LazyLock::new(|| {
    image::Handle::from_bytes(
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../libs/desktop-theme/assets/presets/dota1-ancients/background.webp"
        ))
        .as_slice(),
    )
});
static HUD: std::sync::LazyLock<image::Handle> = std::sync::LazyLock::new(|| {
    image::Handle::from_bytes(include_bytes!("dota1_hud.webp").as_slice())
});

pub(super) fn window<'a>(
    app: &'a App,
    body: Element<'a, Message>,
    pane: input_panel::ComposerPane<'a>,
    size: Size,
) -> Element<'a, Message> {
    let dark = app.appearance.app_theme.extended_palette().is_dark;
    let gold = if dark { Color::from_rgb8(233, 194, 114) } else { Color::from_rgb8(125, 78, 12) };
    let stone = if dark {
        Color::from_rgb8(16, 25, 37)
    } else {
        app.appearance.app_theme.palette().background
    };
    let paper = app.appearance.app_theme.palette().background;
    let (watch, ready, busy, loading, queue) = match app.general_settings.desktop_locale {
        DesktopLocale::SimplifiedChinese => ("观看录像", "待命", "执行中", "载入中", "排队"),
        DesktopLocale::TraditionalChinese => ("觀看錄影", "待命", "執行中", "載入中", "排隊"),
        DesktopLocale::English => ("Watch replay", "Ready", "Running", "Loading", "Queued"),
    };
    let frame = move |_: &iced::Theme| container::Style {
        background: Some(stone.into()),
        border: Border { color: gold.scale_alpha(0.65), width: 1.0, ..Default::default() },
        ..Default::default()
    };
    let mut chat = column![].width(Length::Fill).height(Length::Fill);
    if pane.focused && pane.phase == PanelPhase::Started {
        chat = chat.push(
            container(chat_panel::header::chat_header_view(app))
                .width(Length::Fill)
                .padding([3, 8])
                .style(move |_| container::background(paper)),
        );
    }
    let empty = pane.phase == PanelPhase::Empty;
    let alpha = match (empty, dark) {
        (true, true) => 0.29,
        (true, false) => 0.46,
        (false, true) => 0.82,
        (false, false) => 0.88,
    };
    let battle = image(BATTLE.clone())
        .width(Length::Fill)
        .height(Length::Fill)
        .content_fit(ContentFit::Cover);
    let messages = container(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding([4, 7])
        .style(move |_| container::background(paper.scale_alpha(alpha)));
    chat = chat.push(stack![battle, messages]);
    let mut dock = column![].spacing(5);
    if size.height >= 380.0 && size.width >= 340.0 {
        let lifecycle = pane.runtime.map(|r| &r.request_lifecycle);
        let status = if lifecycle.is_some_and(|r| r.is_requesting) {
            busy
        } else if pane.phase == PanelPhase::Loading {
            loading
        } else {
            ready
        };
        let count = lifecycle.map_or(0, |r| r.queue.len());
        let replay = button(text(watch).size(13).color(gold))
            .padding([4, 6])
            .style(button::text)
            .on_press(Message::View(Box::new(ViewMessage::OpenUrlExternal(REPLAY.into()))));
        let title = if size.width >= 480.0 { "YaphetS  /  Nevermore" } else { "YaphetS" };
        dock = dock.push(
            row![
                text(title).size(13).color(gold),
                replay,
                Space::new().width(Length::Fill),
                text(status).size(13).color(app.appearance.app_theme.palette().text),
                text(format!("{queue}  {count}")).size(13).color(gold),
            ]
            .spacing(8)
            .align_y(iced::Center),
        );
    }
    dock = dock.push(
        responsive(move |bounds| input_panel::view_for_pane(app, bounds.width, pane))
            .height(Length::Shrink),
    );
    // Keep the original minimap, selected hero and inventory together at native scale.
    if size.width >= 372.0 && size.height >= 490.0 {
        let h = (size.height * 0.13).min(82.0);
        let hud =
            image(HUD.clone()).width(h * 356.0 / 82.0).height(h).content_fit(ContentFit::Contain);
        dock = dock.push(container(hud).center_x(Length::Fill));
    }
    chat.push(container(dock).padding([6, 8]).width(Length::Fill).style(frame)).into()
}
