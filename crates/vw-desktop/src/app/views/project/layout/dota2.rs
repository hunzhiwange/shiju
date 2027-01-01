use crate::app::components::{chat_panel, input_panel};
use crate::app::{App, Message, message::ViewMessage};
use config_ui::DesktopLocale;
use desktop_chat_view::panel::PanelPhase;
use iced::{
    Color, ContentFit, Element, Length, Rectangle, Size,
    widget::{Space, button, column, container, image, responsive, row, stack, text},
};

// TI10 lower bracket final, game 3. The HUD is separate from the theme preview.
const REPLAY: &str = "https://www.youtube.com/watch?v=eCAaAXT2PHQ";

pub(super) fn window<'a>(
    app: &'a App,
    body: Element<'a, Message>,
    pane: input_panel::ComposerPane<'a>,
    size: Size,
) -> Element<'a, Message> {
    let paper = app.appearance.app_theme.palette().background;
    let dark = app.appearance.app_theme.extended_palette().is_dark;
    let gold = if dark { Color::from_rgb8(249, 208, 120) } else { Color::from_rgb8(125, 78, 12) };
    let slate = if dark { Color::from_rgb8(17, 23, 29) } else { paper };
    let (watch, ready, busy, loading, queue) = match app.general_settings.desktop_locale {
        DesktopLocale::SimplifiedChinese => ("观看录像", "待命", "执行中", "载入中", "排队"),
        DesktopLocale::TraditionalChinese => ("觀看錄影", "待命", "執行中", "載入中", "排隊"),
        DesktopLocale::English => ("Watch replay", "Ready", "Running", "Loading", "Queued"),
    };
    let skin = app.appearance.active_theme_skin.as_ref();
    static HUD: std::sync::LazyLock<image::Handle> = std::sync::LazyLock::new(|| {
        image::Handle::from_bytes(include_bytes!("dota2_hud.webp").as_slice())
    });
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
    let messages =
        container(body).width(Length::Fill).height(Length::Fill).padding([4, 7]).style(move |_| {
            container::background(paper.scale_alpha(if empty { 0.20 } else { 0.93 }))
        });
    if let Some(path) = skin.and_then(|skin| skin.background_path.as_ref()) {
        let fight = image(image::Handle::from_path(path.clone()))
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(ContentFit::Cover);
        chat = chat.push(stack![fight, messages]);
    } else {
        chat = chat.push(messages);
    }
    let mut dock = column![].spacing(4);
    if size.width >= 340.0 && size.height >= 380.0 {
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
        dock = dock.push(
            row![
                text("TI10  /  G3").size(12).color(gold),
                replay,
                Space::new().width(Length::Fill),
                text(status).size(13).color(app.appearance.app_theme.palette().text),
                text(format!("{queue}  {count}")).size(13).color(gold)
            ]
            .spacing(8)
            .align_y(iced::Center),
        );
    }
    dock = dock.push(
        container(
            responsive(move |bounds| input_panel::view_for_pane(app, bounds.width, pane))
                .height(Length::Shrink),
        )
        .width(Length::Fill)
        .padding([4, 0])
        .style(move |_| container::background(Color { a: 1.0, ..paper })),
    );
    if size.width >= 400.0 && size.height >= 490.0 {
        // Keep the map square and the hero, abilities and inventory at their broadcast aspect.
        let camera = size.width >= 820.0;
        let h = ((size.width - 32.0) / if camera { 7.6 } else { 6.2 })
            .min(size.height * 0.16)
            .min(118.0);
        let region = |x, y, width, height| {
            image(HUD.clone())
                .crop(Rectangle { x, y, width, height })
                .width(h * width as f32 / height as f32)
                .height(h)
                .content_fit(ContentFit::Contain)
        };
        let mut hud = row![region(0, 0, 246, 246)].spacing(4);
        if camera {
            hud = hud.push(region(257, 0, 355, 246));
        }
        hud = hud.push(region(620, 0, 1260, 246));
        dock = dock.push(container(hud).center_x(Length::Fill));
    }
    chat.push(
        container(dock)
            .padding([5, 8])
            .width(Length::Fill)
            .style(move |_| container::background(slate)),
    )
    .into()
}
