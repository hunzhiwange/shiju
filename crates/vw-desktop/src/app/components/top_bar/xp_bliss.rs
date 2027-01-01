use iced::widget::{container, rule};
use iced::{Background, Border, Color, Degrees, Element, Gradient, Length, gradient};

use super::{ClassicThemeChrome, classic_theme_chrome};
use crate::app::{App, Message};

#[derive(Clone, Copy)]
pub(crate) struct Surfaces {
    band_top: Color,
    band_bottom: Color,
    sidebar_top: Color,
    sidebar_bottom: Color,
    edge: Color,
}

impl Surfaces {
    pub(crate) fn active(app: &App) -> Option<Self> {
        let rgb = Color::from_rgb8;
        match classic_theme_chrome(app)? {
            ClassicThemeChrome::WindowsXpLight => Some(Self {
                band_top: rgb(249, 253, 255),
                band_bottom: rgb(217, 232, 250),
                sidebar_top: rgb(245, 250, 255),
                sidebar_bottom: rgb(225, 237, 251),
                edge: rgb(145, 174, 212),
            }),
            ClassicThemeChrome::WindowsXpDark => Some(Self {
                band_top: rgb(35, 56, 89),
                band_bottom: rgb(20, 34, 59),
                sidebar_top: rgb(24, 39, 66),
                sidebar_bottom: rgb(16, 27, 47),
                edge: rgb(60, 86, 130),
            }),
            _ => None,
        }
    }

    fn gradient(top: Color, bottom: Color) -> container::Style {
        container::Style {
            background: Some(Background::Gradient(Gradient::Linear(
                gradient::Linear::new(Degrees(180.0)).add_stop(0.0, top).add_stop(1.0, bottom),
            ))),
            ..Default::default()
        }
    }

    pub(crate) fn toolbar(self) -> container::Style {
        Self::gradient(self.band_top, self.band_bottom)
    }

    pub(crate) fn sidebar(self) -> container::Style {
        Self::gradient(self.sidebar_top, self.sidebar_bottom)
    }

    pub(crate) fn edge(self) -> Color {
        self.edge
    }

    pub(crate) fn divider(self) -> rule::Rule<'static, iced::Theme> {
        rule::horizontal(1)
            .style(move |theme| rule::Style { color: self.edge, ..rule::default(theme) })
    }

    pub(crate) fn conversation<'a>(
        self,
        transcript: Element<'a, Message>,
        input: Element<'a, Message>,
        background: Option<Color>,
        padding: f32,
        empty: bool,
    ) -> Element<'a, Message> {
        use desktop_workspace::views::project::layout::chat::conversation_layout;

        let composer = iced::widget::column![
            self.divider(),
            container(input).width(Length::Fill).padding([6, 8]).style(move |_| self.toolbar()),
        ];
        let layout = conversation_layout(transcript, Some(composer.into()), padding, 0.0, empty);
        container(layout)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(1)
            .style(move |theme: &iced::Theme| container::Style {
                background: Some(background.unwrap_or_else(|| theme.palette().background).into()),
                border: Border::default().width(1).color(self.edge),
                ..Default::default()
            })
            .into()
    }
}
