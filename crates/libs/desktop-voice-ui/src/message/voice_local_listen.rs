//! Keep only a short pre-roll until an on-device utterance begins.
use std::collections::VecDeque;

use audio_capture::{Capture, LiveCapture, LiveFrames, SAMPLE_RATE};
use desktop_voice::local::MAX_RECOGNITION_SECONDS;

const SAMPLES_PER_MS: usize = SAMPLE_RATE as usize / 1000;
const PRE_ROLL_SAMPLES: usize = 320 * SAMPLES_PER_MS;
const ONSET_SAMPLES: usize = 60 * SAMPLES_PER_MS;
const MIN_VOICED_SAMPLES: usize = 120 * SAMPLES_PER_MS;
const PAUSE_SAMPLES: usize = 800 * SAMPLES_PER_MS;
const MAX_TURN_SAMPLES: usize = MAX_RECOGNITION_SECONDS * SAMPLE_RATE as usize;
const MIN_RMS: f32 = 0.008;

pub(super) struct Listener {
    capture: Capture,
    frames: LiveFrames,
    turn: Turn,
}

impl Listener {
    pub(super) fn new(capture: LiveCapture) -> Self {
        let (capture, frames) = capture.into_parts();
        Self { capture, frames, turn: Turn::default() }
    }

    pub(super) fn in_speech(&self) -> bool {
        self.turn.started
    }

    pub(super) fn poll(&mut self, finish: bool) -> Result<Option<Vec<i16>>, String> {
        if self.capture.try_result().is_some() {
            return Err("录音已停止，请检查麦克风或缩短录音后重试。".into());
        }
        while let Some(frame) = self.frames.next_frame() {
            if let Some(pcm) = self.turn.push(&frame) {
                return Ok(Some(pcm));
            }
        }
        Ok(if finish { self.turn.finish() } else { None })
    }
}

#[derive(Default)]
struct Turn {
    pre_roll: VecDeque<i16>,
    pcm: Vec<i16>,
    started: bool,
    voiced: usize,
    quiet: usize,
    noise_rms: f32,
}

impl Turn {
    fn push(&mut self, samples: &[i16]) -> Option<Vec<i16>> {
        if samples.is_empty() {
            return None;
        }
        let power: f32 = samples.iter().map(|&sample| (f32::from(sample) / 32768.0).powi(2)).sum();
        let rms = (power / samples.len() as f32).sqrt();
        let voiced = rms >= (3.0 * self.noise_rms).max(MIN_RMS);
        if !self.started {
            self.pre_roll.extend(samples.iter().copied());
            let excess = self.pre_roll.len().saturating_sub(PRE_ROLL_SAMPLES);
            drop(self.pre_roll.drain(..excess));
            if voiced {
                self.voiced += samples.len();
                if self.voiced >= ONSET_SAMPLES {
                    self.started = true;
                    self.pcm.extend(self.pre_roll.drain(..));
                }
            } else {
                self.voiced = 0;
                self.noise_rms = self.noise_rms * 0.9 + 0.1 * rms;
            }
            return None;
        }

        let accepted = samples.len().min(MAX_TURN_SAMPLES - self.pcm.len());
        self.pcm.extend_from_slice(&samples[..accepted]);
        if voiced {
            self.voiced += accepted;
            self.quiet = 0;
        } else {
            self.quiet += accepted;
        }
        if self.quiet >= PAUSE_SAMPLES || self.pcm.len() == MAX_TURN_SAMPLES {
            let result = self.finish();
            // A click or other short transient never becomes a turn.
            self.started = false;
            self.voiced = 0;
            self.quiet = 0;
            self.pcm.clear();
            return result;
        }
        None
    }

    fn finish(&mut self) -> Option<Vec<i16>> {
        (self.started && self.voiced >= MIN_VOICED_SAMPLES).then(|| std::mem::take(&mut self.pcm))
    }
}

#[cfg(test)]
#[path = "voice_local_listen_tests.rs"]
mod tests;
