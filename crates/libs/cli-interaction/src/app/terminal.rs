use std::time::Instant;

#[cfg(all(not(test), not(target_arch = "wasm32")))]
use super::{
    ActiveRunner, CrosstermBackend, Duration, Event, KeyEventKind, Rect, RunnerControl,
    TERMINAL_EVENT_BUDGET, TerminalMode, TranscriptPager, V3Action, V3GatewayApp, V3Terminal,
    event, io,
};
#[cfg(any(test, target_arch = "wasm32"))]
use super::{
    ActiveRunner, CrosstermBackend, Duration, Event, KeyEventKind, Rect, RunnerControl,
    TERMINAL_EVENT_BUDGET, TerminalMode, TranscriptPager, V3Action, V3GatewayApp, V3Terminal,
    event, io,
};

pub(crate) const FRAME_INTERVAL: Duration = Duration::from_millis(16);
pub(crate) const SPINNER_FRAME_INTERVAL: Duration = Duration::from_millis(90);
pub(crate) const IDLE_POLL_INTERVAL: Duration = Duration::from_millis(50);

#[derive(Debug)]
pub(crate) struct RenderScheduler {
    dirty: bool,
    force_immediate: bool,
    last_draw_at: Option<Instant>,
    terminal_size: (u16, u16),
}

impl RenderScheduler {
    pub(crate) fn new(terminal_size: (u16, u16)) -> Self {
        Self { dirty: true, force_immediate: true, last_draw_at: None, terminal_size }
    }

    pub(crate) fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    pub(crate) fn mark_immediate(&mut self) {
        self.dirty = true;
        self.force_immediate = true;
    }

    pub(crate) fn note_resize(&mut self, width: u16, height: u16) {
        self.terminal_size = (width, height);
        self.mark_immediate();
    }

    pub(crate) fn terminal_size(&self) -> (u16, u16) {
        self.terminal_size
    }

    pub(crate) fn poll_timeout(
        &self,
        now: Instant,
        background_work_remaining: bool,
        animating: bool,
        paste_deadline: Option<Instant>,
    ) -> Duration {
        if background_work_remaining {
            return Duration::ZERO;
        }
        let mut wait = IDLE_POLL_INTERVAL;
        if self.dirty {
            let remaining = if self.force_immediate {
                Duration::ZERO
            } else {
                self.last_draw_at.map_or(Duration::ZERO, |last| {
                    FRAME_INTERVAL.saturating_sub(now.saturating_duration_since(last))
                })
            };
            wait = wait.min(remaining);
        } else if animating {
            let remaining = self.last_draw_at.map_or(Duration::ZERO, |last| {
                SPINNER_FRAME_INTERVAL.saturating_sub(now.saturating_duration_since(last))
            });
            wait = wait.min(remaining);
        }
        if let Some(deadline) = paste_deadline {
            wait = wait.min(deadline.saturating_duration_since(now));
        }
        wait
    }

    pub(crate) fn should_draw(&mut self, now: Instant, animating: bool) -> bool {
        if !self.dirty
            && animating
            && self
                .last_draw_at
                .is_none_or(|last| now.saturating_duration_since(last) >= SPINNER_FRAME_INTERVAL)
        {
            self.dirty = true;
        }
        if !self.dirty {
            return false;
        }
        if self.force_immediate {
            return true;
        }
        self.last_draw_at.is_none_or(|last| now.saturating_duration_since(last) >= FRAME_INTERVAL)
    }

    pub(crate) fn record_draw(&mut self, now: Instant) {
        self.dirty = false;
        self.force_immediate = false;
        self.last_draw_at = Some(now);
    }
}

#[derive(Debug, Default)]
pub(crate) struct TerminalBatchOutcome {
    pub(crate) processed: usize,
    pub(crate) mutated: bool,
    pub(crate) quit: bool,
    pub(crate) resized_to: Option<(u16, u16)>,
    pub(crate) editor_terminal_suspended: Option<vw_tui::ExternalEditorSuspension>,
}

pub(crate) fn apply_ready_terminal_events(
    app: &mut V3GatewayApp,
    runner: &mut ActiveRunner,
    first_event: Event,
    mut read_ready: impl FnMut() -> io::Result<Option<Event>>,
) -> io::Result<TerminalBatchOutcome> {
    let mut outcome = TerminalBatchOutcome::default();
    let mut next_event = Some(first_event);

    while let Some(current_event) = next_event {
        outcome.processed += 1;
        if runner.has_transcript_pager() {
            match current_event {
                Event::Key(key)
                    if matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) =>
                {
                    runner.handle_pager_key(key);
                    outcome.mutated = true;
                }
                Event::Resize(width, height) => {
                    outcome.resized_to = Some((width, height));
                    outcome.mutated = true;
                    runner.refresh_pager(app, width);
                }
                _ => {}
            }
        } else {
            let action = match current_event {
                Event::Key(key)
                    if matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) =>
                {
                    outcome.mutated = true;
                    if key.code == crossterm::event::KeyCode::F(6) {
                        app.select_collaboration(runner.stoppable_collaboration(app));
                        V3Action::None
                    } else {
                        app.widget_mut().handle_key_event(key)
                    }
                }
                Event::Paste(text) => {
                    outcome.mutated = true;
                    app.widget_mut().handle_paste(text)
                }
                Event::Mouse(mouse) => {
                    if !matches!(mouse.kind, crossterm::event::MouseEventKind::Moved) {
                        outcome.mutated = true;
                        app.widget_mut().handle_mouse_event(mouse)
                    } else {
                        V3Action::None
                    }
                }
                Event::Resize(width, height) => {
                    outcome.resized_to = Some((width, height));
                    outcome.mutated = true;
                    let _ = app.resize_reflow_lines(width);
                    V3Action::None
                }
                _ => V3Action::None,
            };

            let opens_editor = matches!(action, V3Action::OpenExternalEditor);
            let suspension = if opens_editor && !runner.editor_in_flight() {
                Some(vw_tui::ExternalEditorSuspension::suspend(app.terminal_mode())?)
            } else {
                None
            };
            let control = runner.execute_action(app, action);
            if let Some(suspension) = suspension {
                if runner.editor_in_flight() {
                    outcome.editor_terminal_suspended = Some(suspension);
                } else {
                    suspension.resume()?;
                }
            }
            if control == RunnerControl::Quit {
                outcome.quit = true;
                break;
            }
        }

        if runner.editor_in_flight()
            || runner.native_copy_requested
            || outcome.processed == TERMINAL_EVENT_BUDGET
        {
            break;
        }
        next_event = read_ready()?;
    }

    Ok(outcome)
}

pub(super) fn run_event_loop(mut app: V3GatewayApp) -> io::Result<()> {
    let backend = CrosstermBackend::new(io::stdout());
    let mut terminal = V3Terminal::with_options(backend)?;
    let mut runner = ActiveRunner::new();
    runner.request_session_bootstrap(&mut app);
    let mut editor_terminal_suspended: Option<vw_tui::ExternalEditorSuspension> = None;
    let mut scheduler = RenderScheduler::new(crossterm::terminal::size()?);

    loop {
        let drain = runner.drain_with_activity(&mut app);
        if drain.changed {
            scheduler.mark_dirty();
        }
        if !runner.session_bootstrap_in_flight {
            let rev_before = app.widget().transcript_revision();
            app.poll_collaboration_history();
            if app.widget().transcript_revision() != rev_before {
                scheduler.mark_dirty();
            }
        }
        if runner.has_transcript_pager()
            && (app.widget().has_overlay() || app.state.overlays.active().is_some())
        {
            runner.transcript_pager = None;
            runner.collaboration_detail = None;
            scheduler.mark_dirty();
        }
        if !runner.editor_in_flight()
            && let Some(suspension) = editor_terminal_suspended.take()
        {
            suspension.resume()?;
            terminal.clear()?;
            let (width, height) = crossterm::terminal::size()?;
            scheduler.note_resize(width, height);
        }
        if runner.editor_in_flight() {
            std::thread::sleep(IDLE_POLL_INTERVAL);
            continue;
        }

        let animating = !runner.has_transcript_pager() && app.widget().is_status_animating();
        let paste_deadline = if runner.has_transcript_pager() {
            None
        } else {
            app.widget().next_paste_flush_deadline()
        };
        let wait =
            scheduler.poll_timeout(Instant::now(), drain.work_remaining, animating, paste_deadline);
        if event::poll(wait)? {
            let first_event = event::read()?;
            let outcome = apply_ready_terminal_events(&mut app, &mut runner, first_event, || {
                if event::poll(Duration::ZERO)? { event::read().map(Some) } else { Ok(None) }
            })?;
            if let Some((width, height)) = outcome.resized_to {
                scheduler.note_resize(width, height);
            } else if outcome.mutated {
                scheduler.mark_dirty();
            }
            if outcome.editor_terminal_suspended.is_some() {
                editor_terminal_suspended = outcome.editor_terminal_suspended;
            }
            if outcome.quit {
                return Ok(());
            }
        }

        if runner.editor_in_flight() {
            continue;
        }

        if runner.native_copy_requested {
            let result = super::native_copy::run(&mut app, &mut runner);
            runner.native_copy_requested = false;
            result?;
            terminal.clear()?;
            let (width, height) = crossterm::terminal::size()?;
            scheduler.note_resize(width, height);
        }

        if !runner.has_transcript_pager()
            && !runner.editor_in_flight()
            && app.widget_mut().flush_paste_burst_if_due(Instant::now())
        {
            scheduler.mark_dirty();
        }
        if runner.refresh_pager(&app, scheduler.terminal_size().0) {
            scheduler.mark_dirty();
        }
        let animating = !runner.has_transcript_pager() && app.widget().is_status_animating();
        let now = Instant::now();
        if scheduler.should_draw(now, animating) {
            draw(&app, runner.transcript_pager.as_mut(), &mut terminal, scheduler.terminal_size())?;
            scheduler.record_draw(Instant::now());
        }
    }
}

pub(super) fn draw(
    app: &V3GatewayApp,
    pager: Option<&mut TranscriptPager>,
    terminal: &mut V3Terminal,
    (width, height): (u16, u16),
) -> io::Result<()> {
    let y = match app.terminal_mode() {
        TerminalMode::Inline => terminal.viewport_area.y.min(height.saturating_sub(1)),
        TerminalMode::Alternate => 0,
    };
    terminal.set_viewport_area(Rect::new(0, y, width, height.saturating_sub(y)));
    terminal.draw(|frame| {
        let area = frame.area();
        if let Some(pager) = pager {
            pager.render(area, frame.buffer_mut());
        } else {
            app.widget().render(area, frame.buffer_mut());
            frame.set_cursor_style(app.widget().cursor_style(area));
            if let Some(position) = app.widget().cursor_pos(area) {
                frame.set_cursor_position(position);
            }
        }
    })
}
