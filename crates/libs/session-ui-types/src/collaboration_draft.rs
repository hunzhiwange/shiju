use serde::{Deserialize, Serialize};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;
use vw_api_session::{
    CollaborationAgent, CollaborationIntent, CollaborationMention, CollaborationMode,
    CollaborationSelection,
};

#[cfg(test)]
#[path = "collaboration_draft_tests.rs"]
mod tests;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DraftError {
    InvalidSelection,
    InvalidInput,
    LostBinding,
}

/// Only persist the visible draft. All ranges here are half-open UTF-8 byte offsets.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollaborationDraftSnapshot {
    pub body: String,
    pub mentions: Vec<CollaborationMention>,
    pub selection: Range<usize>,
    /// Damaged tags retain no identity. Keep their text out of file discovery.
    pub unresolved: Vec<Range<usize>>,
}

#[derive(Clone, Default)]
pub struct CollaborationDraft {
    current: CollaborationDraftSnapshot,
    undo: Vec<CollaborationDraftSnapshot>,
    redo: Vec<CollaborationDraftSnapshot>,
    generation: u64,
}

fn boundary(body: &str, byte: usize) -> bool {
    byte == body.len() || body.grapheme_indices(true).any(|(i, _)| i == byte)
}

impl CollaborationDraft {
    pub fn snapshot(&self) -> CollaborationDraftSnapshot {
        self.current.clone()
    }

    pub fn restore(snapshot: CollaborationDraftSnapshot) -> Result<Self, DraftError> {
        let d = Self { current: snapshot, ..Self::default() };
        if !d.mentions().is_empty() {
            d.build_intent(CollaborationMode::Direct)?;
        }
        let mut end = 0;
        for r in &d.current.unresolved {
            if r.start < end
                || r.is_empty()
                || d.body().get(r.clone()).is_none()
                || d.mentions().iter().any(|m| m.start < r.end && m.end > r.start)
            {
                return Err(DraftError::InvalidInput);
            }
            end = r.end;
        }
        let selection = &d.current.selection;
        if selection.start > selection.end
            || !boundary(d.body(), selection.start)
            || !boundary(d.body(), selection.end)
            || d.atomic(selection.clone()) != *selection
            || d.mentions()
                .iter()
                .any(|m| !boundary(d.body(), m.start) || !boundary(d.body(), m.end))
        {
            return Err(DraftError::InvalidSelection);
        }
        Ok(d)
    }

    pub fn body(&self) -> &str {
        &self.current.body
    }

    pub fn mentions(&self) -> &[CollaborationMention] {
        &self.current.mentions
    }

    pub fn unresolved(&self) -> &[Range<usize>] {
        &self.current.unresolved
    }

    pub fn begin_candidates(&mut self) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.generation
    }

    pub fn is_current(&self, generation: u64) -> bool {
        self.generation == generation
    }

    /// UI positions count Unicode scalars, never terminal columns. Reject split graphemes.
    pub fn char_to_byte(&self, index: usize) -> Option<usize> {
        let byte =
            self.body().char_indices().map(|(i, _)| i).chain([self.body().len()]).nth(index)?;
        boundary(self.body(), byte).then_some(byte)
    }

    pub fn byte_to_char(&self, byte: usize) -> Option<usize> {
        boundary(self.body(), byte).then(|| self.body()[..byte].chars().count())
    }

    pub fn selection_chars(&self) -> Range<usize> {
        let range = &self.current.selection;
        self.body()[..range.start].chars().count()..self.body()[..range.end].chars().count()
    }

    fn atomic(&self, mut range: Range<usize>) -> Range<usize> {
        for m in self.mentions() {
            if range.is_empty() && m.start < range.start && range.start < m.end {
                return m.end..m.end;
            }
            if m.start < range.end && range.start < m.end {
                range.start = range.start.min(m.start);
                range.end = range.end.max(m.end);
            }
        }
        range
    }

    pub fn select_chars(&mut self, range: Range<usize>) -> Result<(), DraftError> {
        let start = self.char_to_byte(range.start).ok_or(DraftError::InvalidSelection)?;
        let end = self.char_to_byte(range.end).ok_or(DraftError::InvalidSelection)?;
        if start > end {
            return Err(DraftError::InvalidSelection);
        }
        let selection = self.atomic(start..end);
        if self.current.selection != selection {
            self.current.selection = selection;
            self.begin_candidates();
        }
        Ok(())
    }

    pub fn insert_agent(&mut self, agent: &CollaborationAgent) -> Result<(), DraftError> {
        if agent.unavailable_reason.is_some()
            || agent.key.trim().is_empty()
            || agent.display_name.trim().is_empty()
            || agent.display_name.contains(['\n', '\r'])
        {
            return Err(DraftError::InvalidInput);
        }
        self.apply(
            self.current.selection.clone(),
            &format!("@{}", agent.display_name),
            Some(&agent.key),
            false,
        )
    }

    /// Use for typing, committed IME text and clipboard text, even if the text is identical.
    pub fn paste(&mut self, text: &str) -> Result<(), DraftError> {
        self.apply(self.current.selection.clone(), text, None, false)
    }

    pub fn backspace(&mut self) -> Result<(), DraftError> {
        let mut range = self.current.selection.clone();
        if range.is_empty() {
            let Some((prev, _)) = self.body()[..range.start].grapheme_indices(true).next_back()
            else {
                return Ok(());
            };
            range.start = prev;
        }
        self.apply(self.atomic(range), "", None, false)
    }

    /// Reconcile a single unknown edit. Only keep unambiguous unchanged edges.
    /// LostBinding reports an applied edit: the caller should prompt for reselection.
    pub fn rebuild(&mut self, body: &str) -> Result<(), DraftError> {
        if self.body() == body {
            return Ok(());
        }
        let common = self
            .body()
            .graphemes(true)
            .zip(body.graphemes(true))
            .take_while(|(a, b)| a == b)
            .map(|(a, _)| a.len())
            .sum::<usize>();
        let suffix = self
            .body()
            .graphemes(true)
            .rev()
            .zip(body.graphemes(true).rev())
            .take_while(|(a, b)| a == b)
            .map(|(a, _)| a.len())
            .sum::<usize>();
        let shorter = self.body().len().min(body.len());
        let start = common.min(shorter - suffix);
        let tail = suffix.min(shorter - common);
        let range = start..self.body().len() - tail;
        let replacement = &body[start..body.len() - tail];
        // When either edge could explain the same edit, no occurrence is authoritative.
        let ambiguous =
            !replacement.is_empty() && (common + suffix > shorter || replacement.contains('@'));
        self.apply(range, replacement, None, ambiguous)
    }

    fn apply(
        &mut self,
        range: Range<usize>,
        text: &str,
        key: Option<&str>,
        ambiguous: bool,
    ) -> Result<(), DraftError> {
        let mut next = self.snapshot();
        next.body.replace_range(range.clone(), text);
        let end = range.start + text.len();
        let shift = |pos: usize| pos - range.end + end;
        let mut lost = false;
        let mut unresolved = Vec::new();
        // Fully replaced tags are intentionally removed. Partial edits leave untrusted text.
        let transform = |r: Range<usize>| {
            if r.end <= range.start {
                Some(r)
            } else if r.start >= range.end {
                Some(shift(r.start)..shift(r.end))
            } else if !ambiguous && range.start <= r.start && range.end >= r.end {
                None
            } else {
                Some(r.start.min(range.start)..shift(r.end.max(range.end)))
            }
        };
        for r in &next.unresolved {
            if let Some(r) = transform(r.clone()) {
                unresolved.push(r);
            }
        }
        next.mentions.retain_mut(|m| {
            let Some(r) = transform(m.start..m.end) else { return false };
            if (m.start < range.end && range.start < m.end)
                || !boundary(&next.body, r.start)
                || !boundary(&next.body, r.end)
            {
                lost = true;
                unresolved.push(r);
                return false;
            }
            m.start = r.start;
            m.end = r.end;
            true
        });
        unresolved.sort_by_key(|r| r.start);
        next.unresolved.clear();
        for r in unresolved {
            if let Some(last) = next.unresolved.last_mut().filter(|last| last.end > r.start) {
                last.end = last.end.max(r.end);
            } else if !r.is_empty() {
                next.unresolved.push(r);
            }
        }
        if let Some(key) = key {
            if !boundary(&next.body, range.start)
                || !boundary(&next.body, end)
                || next.unresolved.iter().any(|r| r.start < end && range.start < r.end)
            {
                return Err(DraftError::InvalidSelection);
            }
            let index = next.mentions.partition_point(|m| m.start < range.start);
            next.mentions.insert(
                index,
                CollaborationMention {
                    key: key.into(),
                    label: text.into(),
                    start: range.start,
                    end,
                },
            );
        }
        let cursor = next
            .body
            .grapheme_indices(true)
            .map(|(i, _)| i)
            .find(|&i| i >= end)
            .unwrap_or(next.body.len());
        next.selection = cursor..cursor;
        if next != self.current {
            self.undo.push(std::mem::replace(&mut self.current, next));
            self.redo.clear();
            self.begin_candidates();
        }
        if lost { Err(DraftError::LostBinding) } else { Ok(()) }
    }

    pub fn undo(&mut self) -> bool {
        let Some(previous) = self.undo.pop() else { return false };
        self.redo.push(std::mem::replace(&mut self.current, previous));
        self.begin_candidates();
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else { return false };
        self.undo.push(std::mem::replace(&mut self.current, next));
        self.begin_candidates();
        true
    }

    /// Preserve byte offsets for existing path scanners.
    pub fn file_scan_body(&self) -> String {
        let mut body = self.body().to_owned();
        for r in
            self.mentions().iter().map(|m| m.start..m.end).chain(self.unresolved().iter().cloned())
        {
            let mask = body[r.clone()]
                .bytes()
                .map(|b| match b {
                    b'\n' | b'\r' => char::from(b),
                    _ => ' ',
                })
                .collect::<String>();
            body.replace_range(r, &mask);
        }
        body
    }

    pub fn intent(
        &self,
        mode: CollaborationMode,
        agents: &[CollaborationAgent],
    ) -> Result<CollaborationIntent, DraftError> {
        if !self.unresolved().is_empty()
            || self.mentions().iter().any(|m| {
                !agents.iter().any(|a| {
                    a.unavailable_reason.is_none()
                        && a.key == m.key
                        && m.label.strip_prefix('@') == Some(a.display_name.as_str())
                })
            })
        {
            return Err(DraftError::LostBinding);
        }
        self.build_intent(mode)
    }

    fn build_intent(&self, mode: CollaborationMode) -> Result<CollaborationIntent, DraftError> {
        let intent = CollaborationIntent {
            body: self.body().to_owned(),
            mode,
            selection: (!self.mentions().is_empty())
                .then(|| CollaborationSelection::Mentions(self.mentions().to_vec())),
        };
        intent.validate().map_err(|_| DraftError::InvalidInput)?;
        Ok(intent)
    }
}

impl std::fmt::Debug for CollaborationDraftSnapshot {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CollaborationDraftSnapshot")
            .field("mentions", &self.mentions.len())
            .field("unresolved", &self.unresolved.len())
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for CollaborationDraft {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.current.fmt(f)
    }
}
