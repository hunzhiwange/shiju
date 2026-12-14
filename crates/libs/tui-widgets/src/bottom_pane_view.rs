use tui_render::renderable::Renderable;
use tui_contracts::action::V3Action;
use crossterm::event::KeyEvent;

pub trait BottomPaneView: Renderable {
    fn handle_key_event(&mut self, _event: KeyEvent) -> V3Action {
        V3Action::None
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ViewCompletion {
    Accepted,
    Cancelled,
}
