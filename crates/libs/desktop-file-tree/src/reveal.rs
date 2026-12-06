use iced::advanced::widget::{
    Operation, operate,
    operation::{Outcome, Scrollable, scrollable},
};
use iced::widget::Id;
use iced::{Rectangle, Task, Vector};

pub(crate) fn scroll_id(root: &str) -> Id {
    Id::from(format!("file-tree:{root}"))
}

pub(crate) fn row_id(path: &str) -> Id {
    Id::from(format!("file-tree-row:{path}"))
}

pub fn ancestors(path: &str) -> impl Iterator<Item = &str> {
    path.match_indices('/').map(|(index, _)| &path[..index])
}

pub fn scroll_to_file(root: &str, path: &str) -> Task<()> {
    operate(RevealFile { scroll: scroll_id(root), row: row_id(path), viewport: None, offset: None })
}

struct RevealFile {
    scroll: Id,
    row: Id,
    viewport: Option<(Rectangle, Rectangle, f32)>,
    offset: Option<f32>,
}

impl Operation for RevealFile {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        content: Rectangle,
        translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        if id == Some(&self.scroll) {
            self.viewport = Some((bounds, content, translation.y));
        }
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if id == Some(&self.row)
            && let Some((viewport, content, offset)) = self.viewport
        {
            let top = bounds.y - offset;
            if top < viewport.y || top + bounds.height > viewport.y + viewport.height {
                let center = bounds.center_y() - content.y - viewport.height / 2.0;
                self.offset = Some(center.clamp(0.0, (content.height - viewport.height).max(0.0)));
            }
        }
    }

    fn finish(&self) -> Outcome<()> {
        match self.offset {
            Some(y) => Outcome::Chain(Box::new(scrollable::scroll_to(
                self.scroll.clone(),
                scrollable::AbsoluteOffset { x: None, y: Some(y) },
            ))),
            None => Outcome::None,
        }
    }
}
