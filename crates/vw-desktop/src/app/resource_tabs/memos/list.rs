use super::*;

impl State {
    pub(super) fn list_indices(&self) -> Vec<usize> {
        let mut indices: Vec<_> = (0..self.book.notes.len())
            .filter(|&i| self.book.notes[i].placement.archived == self.archive)
            .collect();
        indices.sort_by_key(|&i| {
            let placement = self.book.notes[i].placement;
            (!placement.pinned, placement.rank)
        });
        indices
    }

    pub(super) fn select_in_list(&mut self, preferred: usize) -> Task<Message> {
        let index = if self.book.notes[preferred].placement.archived == self.archive {
            preferred
        } else {
            self.list_indices().first().copied().unwrap_or(preferred)
        };
        self.select(index)
    }

    pub(super) fn list_action(&mut self, action: &Action) -> Option<Task<Message>> {
        let task = match *action {
            Action::ListMenu(menu) => {
                self.pressed = None;
                self.menu = menu;
                Task::none()
            }
            Action::PressRow(index) => {
                self.pressed = Some(index);
                self.menu = None;
                Task::none()
            }
            Action::CancelRowDrag => {
                self.pressed = None;
                Task::none()
            }
            Action::ReleaseRow(index) => match self.pressed.take() {
                Some(source) if source == index => self.select(index),
                Some(source) => self.reorder(source, index),
                None => Task::none(),
            },
            Action::BrowseArchive => {
                self.menu = None;
                self.pressed = None;
                self.query.clear();
                self.archive = !self.archive;
                let select = self.select_in_list(self.list_indices().first().copied().unwrap_or(0));
                self.show_list = true;
                select
            }
            Action::DeleteRow(index) => {
                self.menu = None;
                let select = self.select(index);
                self.main.confirmation = Some(Confirm::Delete);
                select
            }
            Action::ListPin(index) | Action::Archive(index) => {
                self.menu = None;
                let placement = &mut self.book.notes.get_mut(index)?.placement;
                let archive = matches!(action, Action::Archive(_));
                if archive {
                    placement.archived = !placement.archived;
                } else {
                    placement.pinned = !placement.pinned;
                }
                let placement = *placement;
                let save = if self.book.notes[index].modified == 0 {
                    self.commit(index, None)
                } else {
                    let stored =
                        self.book.notes[..index].iter().filter(|n| n.modified != 0).count();
                    self.edits.push(Edit::Place(stored, placement));
                    self.changed()
                };
                if archive && self.book.notes[self.main.selected].placement.archived != self.archive
                {
                    let select = self.select_in_list(self.main.selected);
                    self.show_list = true;
                    Task::batch([save, select])
                } else {
                    save
                }
            }
            _ => {
                self.menu = None;
                self.pressed = None;
                return None;
            }
        };
        Some(task)
    }

    fn reorder(&mut self, source: usize, target: usize) -> Task<Message> {
        let pinned = self.book.notes[source].placement.pinned;
        let mut group = self.list_indices();
        group.retain(|&i| self.book.notes[i].placement.pinned == pinned);
        let Some(from) = group.iter().position(|&i| i == source) else { return Task::none() };
        let Some(to) = group.iter().position(|&i| i == target) else { return Task::none() };
        group.remove(from);
        group.insert(to, source);
        // Drafts have a visible rank but acquire a gateway index only on their first edit.
        let mut ranks = vec![None; self.book.notes.len()];
        for (offset, index) in group.into_iter().enumerate() {
            ranks[index] = Some(offset + 1);
        }
        let mut stored = 0;
        let mut changes = Vec::new();
        for (note, rank) in self.book.notes.iter_mut().zip(ranks) {
            if let Some(rank) = rank
                && note.placement.rank != rank
            {
                note.placement.rank = rank;
                if note.modified != 0 {
                    changes.push((stored, rank));
                }
            }
            stored += usize::from(note.modified != 0);
        }
        if changes.is_empty() {
            return Task::none();
        }
        self.edits.push(Edit::SetRanks(changes));
        self.changed()
    }
}
