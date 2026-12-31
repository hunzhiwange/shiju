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
    operate(RevealFile {
        scroll: scroll_id(root),
        row: row_id(path),
        viewport: None,
        offset: None,
        align_top: false,
    })
}

pub fn scroll_to_row_index(
    root: &str,
    row_index: usize,
    row_height: f32,
    viewport_height: f32,
) -> Task<()> {
    let target_y = if viewport_height > 0.0 {
        (row_index as f32 * row_height - viewport_height / 2.0 + row_height / 2.0).max(0.0)
    } else {
        (row_index as f32 * row_height).max(0.0)
    };
    operate(scrollable::scroll_to(
        scroll_id(root),
        scrollable::AbsoluteOffset { x: None, y: Some(target_y) },
    ))
}

pub fn scroll_to_header(scroll: Id, row: Id) -> Task<()> {
    operate(RevealFile { scroll, row, viewport: None, offset: None, align_top: true })
}

struct RevealFile {
    align_top: bool,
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
            if self.align_top {
                self.offset = Some(
                    (bounds.y - content.y).clamp(0.0, (content.height - viewport.height).max(0.0)),
                );
            } else if top < viewport.y || top + bounds.height > viewport.y + viewport.height {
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
