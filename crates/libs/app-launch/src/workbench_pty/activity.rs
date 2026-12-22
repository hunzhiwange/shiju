use std::{collections::VecDeque, time::Instant};

use super::{ProgramStatus, PtySize, opencode};

mod osc;
mod screen;
mod stability;
mod titles;

#[cfg(test)]
mod screen_tests;
#[cfg(test)]
mod stability_tests;

const MAX_TAIL_ROWS: u16 = 32;

mod auggie_autohand_mimo;
mod copilot_cursor_droid;
mod dim_dirac;
mod extended_protocol_only;
mod qoder_trae_nova;
mod shiju_cli;
mod claude_codex;
mod indicators;
mod interrupt;
mod native_only;
mod omp_openclaw;
mod pi_kimi;

#[cfg(test)]
mod base_tests;
#[cfg(test)]
#[path = "activity/native_only_tests.rs"]
mod native_only_tests;
#[cfg(test)]
mod interrupt_tests;
#[cfg(test)]
#[path = "activity/indicators_tests.rs"]
mod indicators_tests;

pub(super) use osc::{Osc7501State, OscProgress};
use stability::KnownApp;

pub(super) struct ActivityTracker {
    osc: osc::OscTracker,
    kimi_moon: Option<char>,
    screen: screen::ScreenTracker,
    stability: stability::StabilityTable,
    // The outer option distinguishes a cached unknown from an unread snapshot.
    detected: [Option<Option<ProgramStatus>>; KnownApp::COUNT],
}

impl Default for ActivityTracker {
    fn default() -> Self {
        Self {
            osc: Default::default(),
            kimi_moon: None,
            screen: Default::default(),
            stability: Default::default(),
            detected: [None; KnownApp::COUNT],
        }
    }
}

pub(super) struct Snapshot<'a> {
    app_id: &'a str,
    osc: &'a osc::OscTracker,
    screen: screen::ScreenHandle<'a>,
}

impl<'a> Snapshot<'a> {
    pub(super) fn title(&self) -> Option<&'a str> {
        self.osc.title()
    }

    pub(super) fn osc7501(&self) -> Option<Osc7501State> {
        self.osc.osc7501_for_app_id(self.app_id)
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) fn osc7501_for(&self, osc_app: &str) -> Option<Osc7501State> {
        self.osc.osc7501_raw(osc_app)
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) fn osc9_4(&self) -> Option<OscProgress> {
        self.osc.progress_for(self.app_id)
    }

    pub(super) fn screen(&self) -> Option<&vt100::Screen> {
        self.screen.get()
    }

    pub(super) fn alternate_screen(&self) -> bool {
        self.screen().is_some_and(vt100::Screen::alternate_screen)
    }

    pub(super) fn bottom_text(&self, max_rows: u16) -> Option<String> {
        let screen = self.screen()?;
        if max_rows == 0 {
            return Some(String::new());
        }
        let (rows, cols) = screen.size();
        let start = rows.saturating_sub(max_rows.min(MAX_TAIL_ROWS));
        Some(screen.contents_between(start, 0, rows - 1, cols))
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) fn bottom_rows(&self, max_rows: u16) -> Option<Vec<String>> {
        let screen = self.screen()?;
        if max_rows == 0 {
            return Some(Vec::new());
        }
        let (rows, cols) = screen.size();
        let skip = rows.saturating_sub(max_rows.min(MAX_TAIL_ROWS)) as usize;
        Some(
            screen
                .rows(0, cols)
                .skip(skip)
                .map(|line| line.trim_end_matches(' ').to_owned())
                .collect(),
        )
    }
}

impl ActivityTracker {
    pub(super) fn append_output(&mut self, output: &[u8], size: PtySize, replay: &mut VecDeque<u8>) {
        self.observe(output, size);
        for chunk in output.chunks(super::REPLAY_CAPACITY) {
            let discard = (replay.len() + chunk.len()).saturating_sub(super::REPLAY_CAPACITY);
            if discard > 0 {
                self.screen.evict(replay, discard);
                replay.drain(..discard);
            }
            replay.extend(chunk);
        }
    }

    pub(super) fn observe(&mut self, output: &[u8], size: PtySize) {
        self.observe_at(output, size, Instant::now());
    }

    fn observe_at(&mut self, output: &[u8], size: PtySize, now: Instant) {
        if output.is_empty() {
            return;
        }
        self.detected.fill(None);
        self.stability.invalidate(now);
        self.osc.observe(output);
        self.screen.observe(output, size);
    }

    pub(super) fn resize(&mut self, size: PtySize) {
        self.detected.fill(None);
        if screen::supported_size(size) {
            self.stability.invalidate(Instant::now());
        } else {
            self.stability = stability::StabilityTable::default();
        }
        self.kimi_moon = None;
        self.screen.resize(size);
    }

    pub(super) fn title(&self) -> Option<String> {
        self.osc.title().map(str::to_owned)
    }

    pub(super) fn status_at(
        &mut self,
        app_id: &str,
        size: PtySize,
        replay: &VecDeque<u8>,
        next: u64,
        now: Instant,
    ) -> Option<ProgramStatus> {
        let known = KnownApp::from_id(app_id)?;
        let raw = if let Some(cached) = self.detected[known as usize] {
            cached
        } else {
            let detected = self.detect(known, app_id, size, replay, next);
            self.detected[known as usize] = Some(detected);
            detected
        };
        let strong_working = self.osc.has_strong_working(app_id);
        let osc_epoch = self.osc.settle_epoch_for(app_id);
        self.stability.resolve(known, raw, strong_working, osc_epoch, now)
    }

    fn detect(
        &mut self,
        known: KnownApp,
        app_id: &str,
        size: PtySize,
        replay: &VecDeque<u8>,
        next: u64,
    ) -> Option<ProgramStatus> {
        let snapshot = Snapshot {
            app_id,
            osc: &self.osc,
            screen: self.screen.handle(size, replay, next),
        };
        let detected = match known {
            KnownApp::OpenCode => opencode::detect(&snapshot),
            KnownApp::Claude | KnownApp::Codex => claude_codex::detect(app_id, &snapshot),
            KnownApp::Gemini | KnownApp::GrokBuild | KnownApp::Hermes => {
                interrupt::detect(app_id, &snapshot)
            }
            KnownApp::Pi => pi_kimi::detect_pi(&snapshot),
            KnownApp::Kimi => pi_kimi::detect_kimi(&snapshot, &mut self.kimi_moon),
            KnownApp::Omp | KnownApp::OpenClaw => omp_openclaw::detect(app_id, &snapshot),
            KnownApp::Mcode => native_only::mcode(&snapshot),
            // dsh 0.2.2-rc.1 requires a profile and ships no interactive terminal profile.
            KnownApp::Dsh => None,
            KnownApp::Agy => indicators::agy(&snapshot),
            KnownApp::ShiJu => shiju_cli::detect(app_id, &snapshot),
            KnownApp::Copilot | KnownApp::Cursor | KnownApp::Droid => {
                copilot_cursor_droid::detect(app_id, &snapshot)
            }
            KnownApp::Auggie | KnownApp::Autohand | KnownApp::MiMoCode => {
                auggie_autohand_mimo::detect(app_id, &snapshot)
            }
            KnownApp::Qoder | KnownApp::Trae | KnownApp::Nova => {
                qoder_trae_nova::detect(app_id, &snapshot)
            }
            KnownApp::DimCode | KnownApp::Dirac => {
                dim_dirac::detect(app_id, &snapshot)
            }
            KnownApp::Aionrs
            | KnownApp::Amp
            | KnownApp::CodeBuddy
            | KnownApp::CortexCode
            | KnownApp::Goose
            | KnownApp::Harn
            | KnownApp::Iflow
            | KnownApp::Junie
            | KnownApp::KiloCode
            | KnownApp::Kiro
            | KnownApp::Poolside
            | KnownApp::Qwen
            | KnownApp::Sigit
            | KnownApp::Snow
            | KnownApp::Stakpak
            | KnownApp::Vibe
            | KnownApp::VtCode => extended_protocol_only::detect(app_id, &snapshot),
        };
        let lazy = snapshot.screen.take_lazy();
        self.screen.commit(lazy);
        detected
    }

    #[cfg(test)]
    pub(super) fn has_screen_parser(&self) -> bool {
        self.screen.has_parser()
    }
}
