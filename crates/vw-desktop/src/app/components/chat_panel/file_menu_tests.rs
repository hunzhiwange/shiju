#![cfg(not(target_arch = "wasm32"))]

use super::*;
use crate::app::message::ChatMessage;
use config_ui::DesktopLocale;
use iced::advanced::{clipboard, renderer::Headless};
use iced::{Event, Font, Renderer, Size, Theme, mouse};
use iced_runtime::user_interface::{Cache, UserInterface};

#[derive(Default)]
struct Geometry {
    labels: Vec<(String, iced::Rectangle)>,
}

impl iced::advanced::widget::Operation for Geometry {
    fn traverse(&mut self, children: &mut dyn FnMut(&mut dyn iced::advanced::widget::Operation)) {
        children(self);
    }

    fn text(
        &mut self,
        _: Option<&iced::advanced::widget::Id>,
        bounds: iced::Rectangle,
        value: &str,
    ) {
        self.labels.push((value.into(), bounds));
    }
}

impl Geometry {
    fn label(&self, value: &str) -> iced::Rectangle {
        self.labels
            .iter()
            .find(|(label, _)| label == value)
            .unwrap_or_else(|| panic!("missing label {value}: {:?}", self.labels))
            .1
    }
}

#[tokio::test]
async fn open_item_appears_above_default_app_and_emits_open_editor_in_all_locales() {
    let mut renderer =
        Renderer::new(Font::DEFAULT, 14.0.into(), Some("tiny-skia")).await.expect("headless");
    let mut app = App::new().0;

    for (locale, preview_label, open_label, default_label) in [
        (DesktopLocale::SimplifiedChinese, "查看", "打开", "用默认应用打开"),
        (DesktopLocale::TraditionalChinese, "檢視", "開啟", "使用預設應用程式開啟"),
        (DesktopLocale::English, "View", "Open", "Open in default app"),
    ] {
        app.general_settings.desktop_locale = locale;
        let element = view(&app, |action| Message::Chat(Box::new(ChatMessage::FileMenuAction(action))), None);
        let mut ui: UserInterface<'_, Message, Theme, Renderer> =
            UserInterface::build(element, Size::new(400.0, 480.0), Cache::new(), &mut renderer);
        let mut positions = Geometry::default();
        ui.operate(&renderer, &mut positions);

        let preview = positions.label(preview_label);
        let open = positions.label(open_label);
        let default_app = positions.label(default_label);
        assert!(preview.y < open.y, "{locale:?}: expected {preview_label} above {open_label}");
        assert!(open.y < default_app.y, "{locale:?}: expected {open_label} above {default_label}",);

        let mut messages = Vec::new();
        ui.update(
            &[
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            ],
            mouse::Cursor::Available(open.center()),
            &mut renderer,
            &mut clipboard::Null,
            &mut messages,
        );
        assert!(matches!(
            messages.as_slice(),
            [Message::Chat(__inner)]
         if matches!(__inner.as_ref(), ChatMessage::FileMenuAction(Action::OpenEditor))));
    }
}
