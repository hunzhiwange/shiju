#[cfg(all(not(test), not(target_arch = "wasm32")))]
use super::{
    GatewayV3Bridge,
    Line,
    TerminalMode,
    TranscriptPager,
    V3GatewayApp,
};
#[cfg(any(test, target_arch = "wasm32"))]
use super::{
    Backend,
    CustomTerminal,
    GatewayV3Bridge,
    Line,
    TerminalMode,
    TranscriptPager,
    V3GatewayApp,
    Write,
    insert_history_lines,
    io,
};

impl V3GatewayApp {
    pub(crate) fn terminal_mode(&self) -> TerminalMode {
        self.terminal_mode
    }

    pub(super) fn command_status_text(&self) -> String {
        let display = GatewayV3Bridge::session_display_data(&self.runtime, &self.state);
        format!(
            "Gateway: {}\nSession: {}\nModel: {}\nPermissions: {}",
            display.gateway_endpoint,
            display.session_id.as_deref().unwrap_or("not created"),
            display.model,
            display.permissions,
        )
    }

    pub(crate) fn transcript_pager(&self, _width: u16) -> TranscriptPager {
        TranscriptPager::new(self.transcript_lines(u16::MAX, true))
    }

    pub(crate) fn transcript_lines(&self, width: u16, include_active: bool) -> Vec<Line<'static>> {
        self.widget.transcript_lines(width, include_active)
    }

    #[cfg(test)]
    pub(crate) fn insert_committed_history<B>(
        &self,
        terminal: &mut CustomTerminal<B>,
        width: u16,
    ) -> io::Result<()>
    where
        B: Backend<Error = io::Error> + Write,
    {
        insert_history_lines(terminal, self.transcript_lines(width, false))
    }

    pub(crate) fn resize_reflow_lines(&mut self, width: u16) -> Option<Vec<Line<'static>>> {
        let change = self.transcript_reflow.note_width(width);
        if change.changed {
            self.transcript_reflow.mark_reflowed_width(width);
            Some(self.transcript_lines(width, true))
        } else {
            None
        }
    }
}
