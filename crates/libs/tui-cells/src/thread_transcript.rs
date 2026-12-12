use std::sync::Arc;

use ratatui::text::Line;

use crate::history_cell::{HistoryCell, PlainHistoryCell, history_cell_for};
use tui_contracts::event::V3DisplayEvent;

pub type TranscriptCells = Vec<Arc<dyn HistoryCell>>;

pub fn events_to_transcript_cells(events: &[V3DisplayEvent]) -> TranscriptCells {
    let mut cells = events
        .iter()
        .map(|event| Arc::<dyn HistoryCell>::from(history_cell_for(event)))
        .collect::<TranscriptCells>();
    if cells.is_empty() {
        cells.push(Arc::new(PlainHistoryCell::label(
            "transcript",
            "No transcript content available",
        )));
    }
    cells
}

pub fn transcript_lines(cells: &[Arc<dyn HistoryCell>], width: u16) -> Vec<Line<'static>> {
    cells.iter().flat_map(|cell| cell.display_lines(width)).collect()
}

#[cfg(test)]
#[path = "thread_transcript_tests.rs"]
mod tests;
