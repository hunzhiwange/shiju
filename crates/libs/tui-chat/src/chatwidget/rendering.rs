use super::status_surfaces::StatusSurface;
use super::*;
use ratatui::text::Text;
use ratatui::widgets::{
    Clear, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState, StatefulWidget, Widget, Wrap,
};
use tui_render::Insets;
use tui_render::renderable::{FlexRenderable, Renderable, RenderableExt, RenderableItem};

impl ChatWidget {
    pub(crate) fn as_renderable(&self) -> RenderableItem<'_> {
        let mut flex = FlexRenderable::new();
        flex.push(
            1,
            RenderableItem::Owned(Box::new(TranscriptAreaRenderable {
                transcript: &self.transcript,
                streaming: &self.streaming,
            })),
        );

        let status = StatusSurface::new(self.status_state.current(), self.turn_lifecycle.elapsed());
        if status.is_visible() {
            flex.push(0, RenderableItem::Owned(Box::new(status)));
        }

        let bottom_surface = self.overlay.as_ref().map_or_else(
            || RenderableItem::Borrowed(&self.bottom_pane as &dyn Renderable),
            |overlay| RenderableItem::Borrowed(overlay as &dyn Renderable),
        );
        flex.push(0, bottom_surface.inset(Insets::tlbr(1, 0, 0, 0)));
        RenderableItem::Owned(Box::new(flex))
    }

    fn note_rendered_width(&self, width: u16) {
        self.last_rendered_width.set(Some(width));
    }
}

struct TranscriptAreaRenderable<'a> {
    transcript: &'a TranscriptState,
    streaming: &'a streaming::StreamingState,
}

impl Renderable for TranscriptAreaRenderable<'_> {
    fn render(&self, area: Rect, buf: &mut Buffer) {
        if area.is_empty() {
            return;
        }
        let content_area = Rect::new(area.x, area.y, area.width.saturating_sub(1), area.height);
        let content_width = content_area.width.max(1);
        self.streaming.sync_answer_for_width(content_width);
        let committed_height = self.transcript.committed_line_count(content_width, true);
        let dynamic_lines = self.transcript.dynamic_lines(content_width, committed_height > 0);
        let rendered_height = committed_height + dynamic_lines.len();
        let viewport_height = usize::from(content_area.height.max(1));
        let scroll_top = self.transcript.viewport_scroll_top(rendered_height, viewport_height);
        let viewport_end = scroll_top.saturating_add(viewport_height).min(rendered_height);
        let mut visible_lines = self.transcript.committed_lines_range(
            content_width,
            true,
            scroll_top.min(committed_height)..viewport_end.min(committed_height),
        );
        let dynamic_start = scroll_top.saturating_sub(committed_height).min(dynamic_lines.len());
        let dynamic_end = viewport_end.saturating_sub(committed_height).min(dynamic_lines.len());
        visible_lines.extend(dynamic_lines[dynamic_start..dynamic_end].iter().cloned());
        let paragraph = Paragraph::new(Text::from(visible_lines)).wrap(Wrap { trim: false });
        Clear.render(area, buf);
        paragraph.render(content_area, buf);
        if rendered_height > viewport_height && area.width > 1 {
            let scrollbar_area = Rect::new(area.right().saturating_sub(1), area.y, 1, area.height);
            let max_top = rendered_height.saturating_sub(viewport_height);
            let mut state = ScrollbarState::new(max_top)
                .position(scroll_top)
                .viewport_content_length(viewport_height);
            Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .begin_symbol(None)
                .end_symbol(None)
                .track_symbol(Some("│"))
                .thumb_symbol("┃")
                .render(scrollbar_area, buf, &mut state);
        }
        self.transcript.finish_render(area, content_area, buf);
    }

    fn desired_height(&self, width: u16) -> u16 {
        let content_width = width.saturating_sub(1).max(1);
        self.streaming.sync_answer_for_width(content_width);
        let committed_height = self.transcript.committed_line_count(content_width, true);
        let dynamic_height =
            self.transcript.dynamic_lines(content_width, committed_height > 0).len();
        committed_height.saturating_add(dynamic_height).try_into().unwrap_or(u16::MAX)
    }
}

impl Renderable for ChatWidget {
    fn render(&self, area: Rect, buf: &mut Buffer) {
        self.as_renderable().render(area, buf);
        self.note_rendered_width(area.width);
    }

    fn desired_height(&self, width: u16) -> u16 {
        self.as_renderable().desired_height(width)
    }

    fn cursor_pos(&self, area: Rect) -> Option<(u16, u16)> {
        self.as_renderable().cursor_pos(area)
    }

    fn cursor_style(&self, area: Rect) -> SetCursorStyle {
        self.as_renderable().cursor_style(area)
    }
}

#[cfg(test)]
#[path = "rendering_tests.rs"]
mod tests;
