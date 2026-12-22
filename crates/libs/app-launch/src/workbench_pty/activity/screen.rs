use std::{cell::OnceCell, collections::VecDeque};

use super::super::PtySize;

const MAX_CSI_SEQ_LEN: usize = 32;

pub(super) fn supported_size(size: PtySize) -> bool {
    (1..=256).contains(&size.rows) && (2..=512).contains(&size.cols)
}

#[derive(Clone, Default)]
pub(super) struct BoundaryMatcher {
    state: BoundaryState,
    seq: Vec<u8>,
}

#[derive(Clone, Copy, Default)]
enum BoundaryState {
    #[default]
    Text,
    Esc,
    Csi,
}

impl BoundaryMatcher {
    fn scan(&mut self, bytes: &[u8]) -> Option<(Vec<u8>, usize)> {
        use BoundaryState::{Csi, Esc, Text};

        for (idx, &byte) in bytes.iter().enumerate() {
            match (self.state, byte) {
                (_, 0x1b) => {
                    self.seq.clear();
                    self.seq.push(0x1b);
                    self.state = Esc;
                }
                (Esc, b'c') => {
                    self.seq.push(b'c');
                    self.state = Text;
                    return Some((std::mem::take(&mut self.seq), idx + 1));
                }
                (Esc, b'[') => {
                    self.seq.push(b'[');
                    self.state = Csi;
                }
                (Esc, _) => {
                    self.seq.clear();
                    self.state = Text;
                }
                (Csi, b'0'..=b'9' | b';' | b'?') => {
                    if self.seq.len() < MAX_CSI_SEQ_LEN {
                        self.seq.push(byte);
                    } else {
                        self.seq.clear();
                        self.state = Text;
                    }
                }
                (Csi, 0x40..=0x7e) => {
                    self.seq.push(byte);
                    self.state = Text;
                    if is_boundary(&self.seq) {
                        return Some((std::mem::take(&mut self.seq), idx + 1));
                    }
                    self.seq.clear();
                }
                (Csi, _) => {
                    self.seq.clear();
                    self.state = Text;
                }
                (Text, _) => {}
            }
        }
        None
    }
}

fn is_boundary(seq: &[u8]) -> bool {
    if seq == b"\x1bc" || seq == b"\x1b[2J" {
        return true;
    }
    if seq.starts_with(b"\x1b[?") && matches!(seq.last(), Some(b'h' | b'l')) {
        let params = &seq[3..seq.len() - 1];
        return params
            .split(|&b| b == b';')
            .any(|mode| matches!(mode, b"1049" | b"1047" | b"47"));
    }
    false
}

// vte can grow its OSC buffer until termination. Metadata is parsed separately,
// so keep control strings out of both the redraw matcher and vt100 entirely.
#[derive(Clone, Copy, Default)]
pub(super) enum Input {
    #[default]
    Text,
    Escape,
    String { osc: bool, escape: bool },
}

impl Input {
    fn filter(&mut self, bytes: &[u8], mut emit: impl FnMut(&[u8])) {
        if matches!(self, Self::Text) && !bytes.contains(&0x1b) {
            emit(bytes);
            return;
        }
        let mut start = 0;
        for (i, &byte) in bytes.iter().enumerate() {
            match self {
                Self::Text if byte == 0x1b => {
                    emit(&bytes[start..i]);
                    *self = Self::Escape;
                }
                Self::Text => continue,
                Self::Escape => match byte {
                    b']' | b'P' | b'X' | b'^' | b'_' => {
                        *self = Self::String { osc: byte == b']', escape: false };
                    }
                    0x1b => {}
                    _ => {
                        emit(&[0x1b, byte]);
                        *self = Self::Text;
                    }
                },
                Self::String { osc, escape } => {
                    if matches!(byte, 0x18 | 0x1a) || (*osc && byte == 7)
                        || (*escape && byte == b'\\')
                    {
                        *self = Self::Text;
                    } else {
                        *escape = byte == 0x1b;
                    }
                }
            }
            start = i + 1;
        }
        if start < bytes.len() && matches!(self, Self::Text) {
            emit(&bytes[start..]);
        }
    }
}

#[derive(Default)]
pub(super) struct ScreenTracker {
    live: Option<LiveScreen>,
    replay_input: Input,
    // Once geometry was invalid, even a complete ring contains stale redraws.
    valid_tail: Option<usize>,
}

#[derive(Default)]
pub(super) struct LiveScreen {
    input: Input,
    boundary: BoundaryMatcher,
    parser: Option<Box<vt100::Parser>>,
}

impl LiveScreen {
    fn process(&mut self, bytes: &[u8], size: PtySize) {
        let Self { input, boundary, parser } = self;
        input.filter(bytes, |chunk| {
            if let Some(parser) = parser {
                parser.process(chunk);
            } else if let Some((prefix, after)) = boundary.scan(chunk) {
                let mut ready = vt100::Parser::new(size.rows, size.cols, 0);
                ready.process(&prefix);
                ready.process(&chunk[after..]);
                *parser = Some(Box::new(ready));
            }
        });
    }
}

pub(super) enum ScreenHandle<'a> {
    Unavailable,
    Existing(&'a vt100::Screen),
    Lazy {
        size: PtySize,
        replay: &'a VecDeque<u8>,
        next: u64,
        valid_tail: Option<usize>,
        replay_input: Input,
        cell: OnceCell<LiveScreen>,
    },
}

impl<'a> ScreenHandle<'a> {
    pub(super) fn get(&self) -> Option<&vt100::Screen> {
        match self {
            Self::Unavailable => None,
            Self::Existing(screen) => Some(*screen),
            Self::Lazy { size, replay, next, valid_tail, replay_input, cell } => {
                cell.get_or_init(|| {
                    build_from_replay(*size, replay, *next, *valid_tail, *replay_input)
                })
                .parser
                .as_ref()
                .map(|parser| parser.screen())
            }
        }
    }

    pub(super) fn take_lazy(self) -> Option<LiveScreen> {
        match self {
            Self::Lazy { cell, .. } => cell.into_inner(),
            _ => None,
        }
    }
}

impl ScreenTracker {
    // Track only string framing at the ring head. An evicted OSC introducer
    // must not expose a fake clear-screen sequence in the retained payload.
    pub(super) fn evict(&mut self, replay: &VecDeque<u8>, count: usize) {
        let (first, second) = replay.as_slices();
        self.replay_input.filter(&first[..count.min(first.len())], |_| {});
        self.replay_input.filter(&second[..count.saturating_sub(first.len())], |_| {});
    }

    pub(super) fn observe(&mut self, output: &[u8], size: PtySize) {
        if !supported_size(size) {
            self.resize(size);
        } else if let Some(live) = &mut self.live {
            live.process(output, size);
        } else if let Some(len) = &mut self.valid_tail {
            *len = len.saturating_add(output.len());
        }
    }

    pub(super) fn resize(&mut self, size: PtySize) {
        if !supported_size(size) {
            self.live = None;
            self.valid_tail = Some(0);
        } else if let Some(parser) = self.live.as_mut().and_then(|live| live.parser.as_mut()) {
            parser.screen_mut().set_size(size.rows, size.cols);
        }
    }

    pub(super) fn handle<'a>(
        &'a self,
        size: PtySize,
        replay: &'a VecDeque<u8>,
        next: u64,
    ) -> ScreenHandle<'a> {
        if !supported_size(size) {
            return ScreenHandle::Unavailable;
        }
        if let Some(live) = &self.live {
            return match &live.parser {
                Some(parser) => ScreenHandle::Existing(parser.screen()),
                None => ScreenHandle::Unavailable,
            };
        }
        if replay.is_empty() || self.valid_tail == Some(0) {
            return ScreenHandle::Unavailable;
        }
        ScreenHandle::Lazy {
            size,
            replay,
            next,
            valid_tail: self.valid_tail,
            replay_input: self.replay_input,
            cell: OnceCell::new(),
        }
    }

    pub(super) fn commit(&mut self, outcome: Option<LiveScreen>) {
        if outcome.is_some() {
            self.live = outcome;
        }
    }

    #[cfg(test)]
    pub(super) fn has_parser(&self) -> bool {
        self.live.as_ref().is_some_and(|live| live.parser.is_some())
    }
}

fn build_from_replay(
    size: PtySize,
    replay: &VecDeque<u8>,
    next: u64,
    valid_tail: Option<usize>,
    replay_input: Input,
) -> LiveScreen {
    let mut live = LiveScreen { input: replay_input, ..LiveScreen::default() };
    if valid_tail.is_none() && next <= replay.len() as u64 {
        live.parser = Some(Box::new(vt100::Parser::new(size.rows, size.cols, 0)));
    }
    let skip = replay.len().saturating_sub(valid_tail.unwrap_or(replay.len()));
    let (first, second) = replay.as_slices();
    live.input.filter(&first[..skip.min(first.len())], |_| {});
    live.input.filter(&second[..skip.saturating_sub(first.len())], |_| {});
    live.process(&first[skip.min(first.len())..], size);
    live.process(&second[skip.saturating_sub(first.len())..], size);
    live
}
