use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::prelude::Widget;
use ratatui::style::Stylize;
use ratatui::text::Line;
use ratatui::widgets::Clear;
use ratatui::widgets::Paragraph;
use ratatui::widgets::WidgetRef;
use ratatui::widgets::Wrap;

const MIN_ANIMATION_HEIGHT: u16 = 37;
const MIN_ANIMATION_WIDTH: u16 = 60;
const GENERIC_WELCOME_FRAME: &str = include_str!("../frames/default/frame_1.txt");

#[derive(Clone, Copy, Debug)]
pub struct WelcomeWidget {
    animations_enabled: bool,
}

impl Default for WelcomeWidget {
    fn default() -> Self {
        Self::new()
    }
}

impl WelcomeWidget {
    #[must_use]
    pub const fn new() -> Self {
        Self { animations_enabled: true }
    }

    #[must_use]
    pub const fn with_animations_enabled(mut self, enabled: bool) -> Self {
        self.animations_enabled = enabled;
        self
    }
}

impl WidgetRef for &WelcomeWidget {
    fn render_ref(&self, area: Rect, buf: &mut Buffer) {
        Clear.render(area, buf);
        let mut lines = Vec::new();
        if self.animations_enabled
            && area.height >= MIN_ANIMATION_HEIGHT
            && area.width >= MIN_ANIMATION_WIDTH
        {
            lines.extend(GENERIC_WELCOME_FRAME.lines().map(Line::from));
            lines.push(Line::default());
        }
        lines.push(Line::from(vec![
            "  ".into(),
            "Welcome to ".into(),
            "ShiJu".bold(),
            ", your autonomous agent runtime".into(),
        ]));
        Paragraph::new(lines).wrap(Wrap { trim: false }).render(area, buf);
    }
}

#[cfg(test)]
#[path = "welcome_tests.rs"]
mod tests;
