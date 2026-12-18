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

#[derive(Default)]
pub(super) enum ScreenTracker {
    #[default]
    Uninit,
    AwaitingBoundary(BoundaryMatcher),
    Ready(Box<vt100::Parser>),
}

pub(super) enum LazyOutcome {
    Unavailable,
    AwaitingBoundary(BoundaryMatcher),
    Ready(Box<vt100::Parser>),
}

pub(super) enum ScreenHandle<'a> {
    Unavailable,
    Existing(&'a vt100::Screen),
    Lazy {
        size: PtySize,
        replay: &'a VecDeque<u8>,
        next: u64,
        cell: OnceCell<LazyOutcome>,
    },
}

impl<'a> ScreenHandle<'a> {
    pub(super) fn get(&self) -> Option<&vt100::Screen> {
        match self {
            Self::Unavailable => None,
            Self::Existing(screen) => Some(*screen),
            Self::Lazy { size, replay, next, cell } => {
                match cell.get_or_init(|| build_from_replay(*size, replay, *next)) {
                    LazyOutcome::Ready(parser) => Some(parser.screen()),
                    LazyOutcome::AwaitingBoundary(_) | LazyOutcome::Unavailable => None,
                }
            }
        }
    }

    pub(super) fn take_lazy(self) -> Option<LazyOutcome> {
        match self {
            Self::Lazy { cell, .. } => cell.into_inner(),
            Self::Unavailable | Self::Existing(_) => None,
        }
    }
}

impl ScreenTracker {
    pub(super) fn observe(&mut self, output: &[u8], size: PtySize) {
        if !supported_size(size) {
            *self = Self::Uninit;
            return;
        }
        match self {
            Self::Uninit => {}
            Self::Ready(parser) => {
                parser.process(output);
            }
            Self::AwaitingBoundary(matcher) => {
                if let Some((prefix, after)) = matcher.scan(output) {
                    let mut parser = vt100::Parser::new(size.rows, size.cols, 0);
                    parser.process(&prefix);
                    parser.process(&output[after..]);
                    *self = Self::Ready(Box::new(parser));
                }
            }
        }
    }

    pub(super) fn resize(&mut self, size: PtySize) {
        if !supported_size(size) {
            *self = Self::Uninit;
            return;
        }
        if let Self::Ready(parser) = self {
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
        match self {
            Self::Ready(parser) => ScreenHandle::Existing(parser.screen()),
            Self::AwaitingBoundary(_) => ScreenHandle::Unavailable,
            Self::Uninit => ScreenHandle::Lazy { size, replay, next, cell: OnceCell::new() },
        }
    }

    pub(super) fn commit(&mut self, outcome: Option<LazyOutcome>) {
        if let Some(outcome) = outcome {
            match outcome {
                LazyOutcome::Ready(parser) => *self = Self::Ready(parser),
                LazyOutcome::AwaitingBoundary(matcher) => *self = Self::AwaitingBoundary(matcher),
                LazyOutcome::Unavailable => {}
            }
        }
    }

    #[cfg(test)]
    pub(super) fn has_parser(&self) -> bool {
        matches!(self, Self::Ready(_))
    }
}

fn build_from_replay(size: PtySize, replay: &VecDeque<u8>, next: u64) -> LazyOutcome {
    if !supported_size(size) || replay.is_empty() {
        return LazyOutcome::Unavailable;
    }
    let (first, second) = replay.as_slices();
    if next <= replay.len() as u64 {
        let mut parser = vt100::Parser::new(size.rows, size.cols, 0);
        parser.process(first);
        parser.process(second);
        return LazyOutcome::Ready(Box::new(parser));
    }

    let mut matcher = BoundaryMatcher::default();
    if let Some((prefix, after)) = matcher.scan(first) {
        let mut parser = vt100::Parser::new(size.rows, size.cols, 0);
        parser.process(&prefix);
        parser.process(&first[after..]);
        parser.process(second);
        LazyOutcome::Ready(Box::new(parser))
    } else if let Some((prefix, after)) = matcher.scan(second) {
        let mut parser = vt100::Parser::new(size.rows, size.cols, 0);
        parser.process(&prefix);
        parser.process(&second[after..]);
        LazyOutcome::Ready(Box::new(parser))
    } else {
        LazyOutcome::AwaitingBoundary(matcher)
    }
}
