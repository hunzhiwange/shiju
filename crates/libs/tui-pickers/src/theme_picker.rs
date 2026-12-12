use tui_widgets::list_selection_view::{
    ListSelectionView, SelectionItem, SelectionViewParams,
};
use tui_render::renderable::Renderable;
use tui_contracts::action::{V3Action, V3SelectionItem};
use crossterm::event::KeyEvent;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::Line;
use ratatui::widgets::Widget;
struct ThemePreview;
impl Renderable for ThemePreview {
    fn render(&self, area: Rect, buf: &mut Buffer) {
        Line::from("Preview is supplied by ShiJu").render(area, buf);
    }
    fn desired_height(&self, _width: u16) -> u16 {
        1
    }
}
pub struct ThemePicker {
    view: ListSelectionView,
}
impl ThemePicker {
    pub fn new(items: Vec<V3SelectionItem>) -> Self {
        Self {
            view: ListSelectionView::new(SelectionViewParams {
                surface: "theme".into(),
                title: Some("Theme".into()),
                items: items.into_iter().map(SelectionItem::from_v3).collect(),
                side_content: Box::new(ThemePreview),
                side_content_min_width: 20,
                ..Default::default()
            }),
        }
    }
    pub fn handle_key_event(&mut self, event: KeyEvent) -> V3Action {
        self.view.handle_key_event(event)
    }
}
impl Renderable for ThemePicker {
    fn render(&self, area: Rect, buf: &mut Buffer) {
        self.view.render(area, buf);
    }
    fn desired_height(&self, width: u16) -> u16 {
        self.view.desired_height(width)
    }
}
#[cfg(test)]
#[path = "theme_picker_tests.rs"]
mod tests;
