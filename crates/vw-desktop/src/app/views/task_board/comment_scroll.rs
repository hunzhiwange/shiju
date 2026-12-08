use crate::app::Message;
use iced::advanced::widget::{Operation, operate, operation};
use iced::widget::Id;
use iced::{Rectangle, Task, Vector};

pub(super) const ID: &str = "task-detail-content";

pub(super) fn row_id(comment_id: &str) -> Id {
    format!("task-detail-comment-row-{comment_id}").into()
}

pub(in crate::app) fn reveal(comment_id: &str, prefer_bottom: bool) -> Task<Message> {
    operate(RevealComment { row_id: row_id(comment_id), prefer_bottom, viewport: None, row: None })
        .discard()
}

struct RevealComment {
    row_id: Id,
    prefer_bottom: bool,
    viewport: Option<(Rectangle, Rectangle, f32)>,
    row: Option<Rectangle>,
}

impl Operation for RevealComment {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        content: Rectangle,
        translation: Vector,
        _: &mut dyn operation::Scrollable,
    ) {
        if id == Some(&Id::new(ID)) {
            self.viewport = Some((bounds, content, translation.y));
        }
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if id == Some(&self.row_id) {
            self.row = Some(bounds);
        }
    }

    fn finish(&self) -> operation::Outcome<()> {
        let (Some((viewport, content, offset)), Some(row)) = (self.viewport, self.row) else {
            return operation::Outcome::None;
        };
        let row_top = row.y - content.y;
        let bottom = (content.height - viewport.height).max(0.0);
        // In the narrow layout, the properties can extend past the last comment.
        let y = if self.prefer_bottom && row_top >= bottom {
            bottom
        } else {
            let row_bottom = row_top + row.height;
            offset.max(row_bottom - viewport.height).min(row_top).clamp(0.0, bottom)
        };
        if y == offset {
            return operation::Outcome::None;
        }
        operation::Outcome::Chain(Box::new(operation::scrollable::scroll_to(
            Id::new(ID),
            operation::scrollable::AbsoluteOffset { x: None, y: Some(y) },
        )))
    }
}
