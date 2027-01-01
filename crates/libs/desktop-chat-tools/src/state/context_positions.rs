use super::{ManualContextItem, SessionToolSelectorState};

/// Source byte positions, in display order. At one byte the caret may sit
/// between two labels, so remember which label is immediately to its right.
#[derive(Clone, Default)]
pub(super) struct ContextPositions {
    body: String,
    entries: Vec<(ManualContextItem, usize)>,
    before: Option<ManualContextItem>,
    selected: Vec<ManualContextItem>,
}

impl std::fmt::Debug for ContextPositions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ContextPositions").field("count", &self.entries.len()).finish()
    }
}

impl ContextPositions {
    pub(super) fn remove(&mut self, item: &ManualContextItem) {
        self.selected.retain(|key| key != item);
        if let Some(index) = self.entries.iter().position(|(key, _)| key == item) {
            let (_, byte) = self.entries.remove(index);
            if self.before.as_ref() == Some(item) {
                self.before = self
                    .entries
                    .get(index)
                    .filter(|(_, at)| *at == byte)
                    .map(|(key, _)| key.clone());
            }
        }
        if self.entries.is_empty() {
            *self = Self::default();
        }
    }

    fn update(&mut self, body: &str, caret: usize) {
        if self.body != body {
            self.selected.clear();
            // Bias repeated text towards the committed caret. Typing "a" in
            // "aaa" must shift only labels to the right of the insertion.
            let suffix = self
                .body
                .chars()
                .rev()
                .zip(body[caret..].chars().rev())
                .take_while(|(a, b)| a == b)
                .map(|(c, _)| c.len_utf8())
                .sum::<usize>();
            let old_end = self.body.len() - suffix;
            let new_end = body.len() - suffix;
            let start = self.body[..old_end]
                .chars()
                .zip(body[..new_end].chars())
                .take_while(|(a, b)| a == b)
                .map(|(c, _)| c.len_utf8())
                .sum::<usize>();
            let mut after_caret = false;
            for (item, byte) in &mut self.entries {
                after_caret |= self.before.as_ref() == Some(&*item);
                if *byte > start || (*byte == start && after_caret) {
                    *byte = new_end + byte.saturating_sub(old_end);
                }
            }
            self.body.clear();
            self.body.push_str(body);
        }
        if self
            .before
            .as_ref()
            .is_some_and(|next| !self.entries.iter().any(|(key, at)| key == next && *at == caret))
        {
            self.before = None;
        }
    }

    fn insert(&mut self, item: ManualContextItem, caret: usize) {
        if self.entries.iter().any(|(key, _)| *key == item) {
            return;
        }
        let index = self
            .entries
            .iter()
            .position(|(key, at)| *at > caret || self.before.as_ref() == Some(key))
            .unwrap_or(self.entries.len());
        self.entries.insert(index, (item, caret));
    }
}

impl SessionToolSelectorState {
    pub fn sync_context_positions(&mut self, body: &str, caret: usize) {
        if !self.has_manual_context_selection() {
            self.positions = ContextPositions::default();
            return;
        }
        let caret = body.floor_char_boundary(caret.min(body.len()));
        self.positions.update(body, caret);
        if self.positions.entries.len()
            == self.manual_tools.len() + self.manual_skills.len() + self.selected_shiju_skills.len()
        {
            return;
        }
        for id in &self.manual_tools {
            self.positions.insert(ManualContextItem::Tool(id.clone()), caret);
        }
        for id in &self.manual_skills {
            self.positions.insert(ManualContextItem::Skill(id.clone()), caret);
        }
        for &id in self.selected_shiju_skills.keys() {
            self.positions.insert(ManualContextItem::Shiju(id), caret);
        }
    }

    pub fn context_position(&self, item: &ManualContextItem) -> Option<(usize, usize)> {
        self.positions
            .entries
            .iter()
            .enumerate()
            .find(|(_, (key, _))| key == item)
            .map(|(index, (_, byte))| (*byte, index))
    }

    pub fn context_after_cursor(&self) -> Option<&ManualContextItem> {
        self.positions.before.as_ref()
    }

    pub fn set_context_after_cursor(&mut self, next: Option<ManualContextItem>) {
        self.positions.before = next;
    }
}

impl ManualContextItem {
    pub fn marker(&self) -> String {
        match self {
            Self::Tool(id) => format!("[[tool:{id}]]"),
            Self::Skill(id) => format!("[[skill:{id}]]"),
            Self::Shiju(id) => format!("[[shiju:{id}]]"),
        }
    }

    /// Keep malformed, unavailable and duplicate references as literal text.
    pub fn parse_paste(
        input: &str,
        mut available: impl FnMut(&Self) -> bool,
    ) -> (String, Vec<(Self, usize)>) {
        let mut text = String::new();
        let mut items = Vec::new();
        let mut last = 0;
        for (start, _) in input.match_indices("[[") {
            if start < last {
                continue;
            }
            let tail = &input[start + 2..];
            let Some(end) = tail.find(['[', ']', '\r', '\n']) else { break };
            if !tail[end..].starts_with("]]") {
                continue;
            }
            let Some((kind, id)) = tail[..end].split_once(':') else { continue };
            if id.trim().is_empty() || id.trim() != id {
                continue;
            }
            let item = match kind {
                "tool" => Self::Tool(id.to_owned()),
                "skill" => Self::Skill(id.to_owned()),
                "shiju" => match id.parse() {
                    Ok(id) => Self::Shiju(id),
                    Err(_) => continue,
                },
                _ => continue,
            };
            if items.iter().any(|(key, _)| key == &item) || !available(&item) {
                continue;
            }
            text.push_str(&input[last..start]);
            items.push((item, text.len()));
            last = start + end + 4;
        }
        text.push_str(&input[last..]);
        (text, items)
    }

    pub fn marked_text<'a>(
        text: &str,
        items: impl IntoIterator<Item = (&'a Self, usize)>,
    ) -> String {
        let mut output = String::new();
        let mut last = 0;
        for (item, at) in items {
            let Some(part) = text.get(last..at) else { continue };
            output.push_str(part);
            output.push_str(&item.marker());
            last = at;
        }
        output.push_str(&text[last..]);
        output
    }
}

impl SessionToolSelectorState {
    pub fn context_entries(&self) -> &[(ManualContextItem, usize)] {
        &self.positions.entries
    }

    pub fn selected_tags(&self) -> &[ManualContextItem] {
        &self.positions.selected
    }

    pub fn select_tags(&mut self, selected: Vec<ManualContextItem>) {
        self.positions.selected = selected;
    }

    pub fn place_context(&mut self, item: ManualContextItem, at: usize) {
        self.positions.entries.retain(|(key, _)| key != &item);
        self.positions.insert(item, at);
    }
}

impl SessionToolSelectorState {
    /// Refer to the sorted tool/skill lists already present in session_control_selection.
    /// Offsets are relative to the trimmed body that is actually sent.
    pub fn context_layout(&self, body: &str) -> Option<String> {
        use ManualContextItem::*;
        let leading = body.len() - body.trim_start().len();
        let len = body.trim().len();
        let mut parts = Vec::new();
        for (item, byte) in self.context_entries() {
            let at = byte.saturating_sub(leading).min(len);
            let key = match item {
                Tool(id) => format!("t{}", self.manual_tools.iter().position(|v| v == id)?),
                Skill(id) => format!("s{}", self.manual_skills.iter().position(|v| v == id)?),
                Shiju(id) => format!("h{id}"),
            };
            parts.push(format!("{key}={at}"));
        }
        // Legacy history already puts a single ordinary leading tag at byte zero.
        if parts.is_empty() || (parts.len() == 1 && matches!(parts[0].as_str(), "s0=0" | "t0=0")) {
            return None;
        }
        Some(format!("inline: {}", parts.join(" ")))
    }
}
