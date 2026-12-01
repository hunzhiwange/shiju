use iced::advanced::widget::{Operation, operate, operation};
use iced::widget::{Id, operation as scroll};
use iced::{Rectangle, Task, Vector};

pub(super) fn scroll_id() -> Id {
    Id::new("global_search_results")
}

pub(super) fn row_id(index: usize) -> Id {
    format!("global_search_result_{index}").into()
}

pub fn reset_scroll<Message>() -> Task<Message> {
    scroll::scroll_to(scroll_id(), scroll::AbsoluteOffset { x: None, y: Some(0.0) })
}

pub fn reveal_result(index: usize) -> Task<()> {
    operate(RevealResult {
        scroll_id: scroll_id(),
        row_id: row_id(index),
        viewport: None,
        row: None,
    })
}

struct RevealResult {
    scroll_id: Id,
    row_id: Id,
    viewport: Option<(Rectangle, Vector)>,
    row: Option<Rectangle>,
}

impl Operation for RevealResult {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if id == Some(&self.row_id) {
            self.row = Some(bounds);
        }
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        _: Rectangle,
        translation: Vector,
        _: &mut dyn operation::Scrollable,
    ) {
        if id == Some(&self.scroll_id) {
            self.viewport = Some((bounds, translation));
        }
    }

    fn finish(&self) -> operation::Outcome<()> {
        let (Some((viewport, translation)), Some(row)) = (self.viewport, self.row) else {
            return operation::Outcome::None;
        };
        // Align an oversized row at its top. Otherwise scroll only enough to show it.
        let row_top = row.y - viewport.y;
        let min_offset = row_top + row.height - viewport.height;
        let offset = translation.y.max(min_offset).min(row_top);
        if offset == translation.y {
            return operation::Outcome::None;
        }
        operation::Outcome::Chain(Box::new(operation::scrollable::scroll_to(
            self.scroll_id.clone(),
            scroll::AbsoluteOffset { x: None, y: Some(offset) },
        )))
    }
}
