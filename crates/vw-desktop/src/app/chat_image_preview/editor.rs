mod layer;
mod viewport;

use std::sync::Arc;

use iced::{Color, Point, Vector};
use image::{Pixel, Rgba, RgbaImage};
use tiny_skia::{Pixmap, Transform};

use self::layer::{Layer, TextLayer};
pub(crate) use self::viewport::view;

const HISTORY_LIMIT: usize = 100;
const TEXT_LIMIT: usize = 512;
const DEFAULT_COLOR: Color = Color::from_rgb8(225, 48, 58);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Zoom {
    Fit,
    Percent(u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tool {
    Select,
    Pen,
    Text,
    Shape(Shape),
    Eraser,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shape {
    Line,
    Arrow,
    Rectangle,
    Ellipse,
    Triangle,
    Diamond,
    Star,
    Heart,
}

#[derive(Debug, Clone)]
pub(crate) enum Edit {
    FitPercent { image_id: u64, percent: u16 },
    Gesture(GestureEdit),
}

#[derive(Debug, Clone)]
pub(crate) struct GestureEdit(Change);

#[derive(Debug, Clone)]
enum Change {
    Add(Layer),
    Select(Option<usize>),
    Move { index: usize, delta: Vector },
    Erase(Vec<usize>),
    Text { index: Option<usize>, origin: Point, size: f32, wrap_width: f32 },
}

#[derive(Debug, Clone, Default)]
struct Revision {
    id: u64,
    layers: Arc<Vec<Layer>>,
}

#[derive(Debug, Clone)]
struct TextDraft {
    index: Option<usize>,
    origin: Point,
    size: f32,
    wrap_width: f32,
    color: Color,
    value: String,
    preview: Option<Layer>,
}

impl TextDraft {
    fn refresh_preview(&mut self) {
        self.preview =
            Layer::text(self.origin, &self.value, self.size, self.wrap_width, self.color);
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Editor {
    pub(crate) tool: Tool,
    pub(crate) color: Color,
    current: Revision,
    next_id: u64,
    saved_id: u64,
    selection: Option<usize>,
    undo_stack: Vec<Revision>,
    redo_stack: Vec<Revision>,
    draft: Option<TextDraft>,
    draft_id: u64,
}

impl Default for Editor {
    fn default() -> Self {
        Self {
            tool: Tool::Select,
            color: DEFAULT_COLOR,
            current: Revision::default(),
            next_id: 1,
            saved_id: 0,
            selection: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            draft: None,
            draft_id: 0,
        }
    }
}

impl Editor {
    pub(crate) fn is_dirty(&self) -> bool {
        let changed_draft = self.draft.as_ref().is_some_and(|draft| {
            let original = draft.index.and_then(|index| self.current.layers.get(index));
            let previous = original.and_then(Layer::text_content).map(|text| text.value.as_ref());
            draft.value.trim() != previous.unwrap_or_default()
                || original.is_some_and(|layer| draft.color != layer.color)
        });
        self.current.id != self.saved_id || changed_draft
    }

    pub(crate) fn mark_saved(&mut self) {
        self.saved_id = self.current.id;
    }

    pub(crate) fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub(crate) fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub(crate) fn undo(&mut self) {
        if let Some(previous) = self.undo_stack.pop() {
            self.redo_stack.push(std::mem::replace(&mut self.current, previous));
            self.selection = None;
            self.cancel_text();
        }
    }

    pub(crate) fn redo(&mut self) {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(std::mem::replace(&mut self.current, next));
            self.selection = None;
            self.cancel_text();
        }
    }

    pub(crate) fn has_selection(&self) -> bool {
        self.selection.is_some()
    }

    pub(crate) fn delete_selected(&mut self) {
        if let Some(index) = self.selection {
            self.erase(&[index]);
        }
    }

    pub(crate) fn set_color(&mut self, color: Color) {
        self.color = color;
        if let Some(draft) = &mut self.draft {
            draft.color = color;
            draft.refresh_preview();
            self.draft_id += 1;
        } else if self.tool == Tool::Select
            && let Some(index) = self.selection
            && let Some(layer) = self.current.layers.get(index)
            && color != layer.color
        {
            let Some(recolored) = layer.recolor(color) else { return };
            self.edit_layers(|layers| layers[index] = recolored);
        }
    }

    pub(crate) fn text_draft(&self) -> Option<&str> {
        self.draft.as_ref().map(|draft| draft.value.as_str())
    }

    pub(crate) fn set_text_draft(&mut self, value: String) {
        if let Some(draft) = &mut self.draft {
            draft.value = value.chars().take(TEXT_LIMIT).collect();
            draft.refresh_preview();
            self.draft_id += 1;
        }
    }

    pub(crate) fn commit_text(&mut self) {
        let Some(draft) = self.draft.take() else { return };
        self.draft_id += 1;
        let Some(layer) = draft.preview else {
            if draft.value.trim().is_empty()
                && let Some(index) = draft.index
            {
                self.erase(&[index]);
            }
            return;
        };
        if let Some(index) = draft.index {
            if let Some(original) = self.current.layers.get(index)
                && (original.color != layer.color
                    || original.text_content().map(|text| &text.value)
                        != layer.text_content().map(|text| &text.value))
            {
                self.edit_layers(|layers| layers[index] = layer);
            }
            self.selection = Some(index);
        } else {
            self.add(layer);
        }
    }

    pub(crate) fn cancel_text(&mut self) {
        if self.draft.take().is_some() {
            self.draft_id += 1;
        }
    }

    pub(crate) fn apply(&mut self, edit: Edit) {
        let Edit::Gesture(GestureEdit(change)) = edit else { return };
        match change {
            Change::Add(layer) => self.add(layer),
            Change::Select(index) => self.select(index),
            Change::Move { index, delta } => {
                if self.current.layers.get(index).is_some() && delta != Vector::ZERO {
                    self.edit_layers(|layers| layers[index].origin = layers[index].origin + delta);
                }
                self.select(Some(index));
            }
            Change::Erase(indices) => self.erase(&indices),
            Change::Text { index, origin, size, wrap_width } => {
                self.begin_text(index, origin, size, wrap_width);
            }
        }
    }

    pub(crate) fn composite(&self, source: &RgbaImage) -> Option<RgbaImage> {
        let mut result = source.clone();
        if self.current.layers.is_empty() {
            return Some(result);
        }

        let mut overlay = Pixmap::new(source.width(), source.height())?;
        for layer in self.current.layers.iter() {
            layer.draw(&mut overlay, Transform::identity());
        }
        for (target, annotation) in result.pixels_mut().zip(overlay.pixels()) {
            if annotation.alpha() != 0 {
                let color = annotation.demultiply();
                target.blend(&Rgba([color.red(), color.green(), color.blue(), color.alpha()]));
            }
        }
        Some(result)
    }

    fn begin_text(&mut self, index: Option<usize>, origin: Point, size: f32, wrap_width: f32) {
        let mut draft = TextDraft {
            index,
            origin,
            size,
            wrap_width,
            color: self.color,
            value: String::new(),
            preview: None,
        };
        if let Some(layer) = index.and_then(|index| self.current.layers.get(index))
            && let Some(TextLayer { value, size, wrap_width, .. }) = layer.text_content()
        {
            draft.origin = layer.origin;
            draft.size = *size;
            draft.wrap_width = *wrap_width;
            draft.color = layer.color;
            draft.value = value.to_string();
            draft.preview = Some(layer.clone());
            self.color = layer.color;
        }
        self.selection = index;
        self.draft = Some(draft);
        self.draft_id += 1;
    }

    fn edit_layers(&mut self, edit: impl FnOnce(&mut Vec<Layer>)) {
        self.undo_stack.push(self.current.clone());
        if self.undo_stack.len() > HISTORY_LIMIT {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
        self.current.id = self.next_id;
        self.next_id += 1;
        edit(Arc::make_mut(&mut self.current.layers));
    }

    fn add(&mut self, layer: Layer) {
        self.selection = Some(self.current.layers.len());
        self.edit_layers(|layers| layers.push(layer));
    }

    fn select(&mut self, index: Option<usize>) {
        self.selection = index.filter(|index| self.current.layers.get(*index).is_some());
        if let Some(index) = self.selection {
            self.color = self.current.layers[index].color;
        }
    }

    fn erase(&mut self, indices: &[usize]) {
        if indices.is_empty() {
            return;
        }
        self.edit_layers(|layers| {
            let mut index = 0;
            layers.retain(|_| {
                let keep = !indices.contains(&index);
                index += 1;
                keep
            });
        });
        self.selection = None;
    }

    fn hit(&self, point: Point, tolerance: f32, skip: &[usize], tool: Tool) -> Option<usize> {
        self.current.layers.iter().enumerate().rev().find_map(|(index, layer)| {
            if skip.contains(&index) || (tool == Tool::Text && layer.text_content().is_none()) {
                return None;
            }
            let allow_interior = tool != Tool::Eraser;
            layer.hit(point, tolerance, allow_interior).then_some(index)
        })
    }
}
