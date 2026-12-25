use super::*;

impl State {
    pub(super) fn in_folder(&self, index: usize) -> bool {
        let placement = self.book.notes[index].placement;
        placement.trashed == self.trash && (self.trash || placement.archived == self.archive)
    }

    pub(super) fn delete_notes(&mut self, indices: Vec<usize>) -> Task<Message> {
        self.move_or_remove(indices, false)
    }

    // Descending indices keep both local and persisted positions stable across removals.
    fn move_or_remove(&mut self, indices: Vec<usize>, restore: bool) -> Task<Message> {
        if indices.is_empty()
            || indices.iter().any(|&i| i >= self.book.notes.len() || !self.in_folder(i))
        {
            return Task::none();
        }
        self.batch.reset();
        self.menu = None;
        self.pressed = None;
        let mut stored = self.book.notes.iter().filter(|n| n.modified != 0).count();
        let mut end = self.book.notes.len();
        let before = self.edits.len();
        for index in indices {
            stored -= self.book.notes[index..end].iter().filter(|n| n.modified != 0).count();
            end = index;
            if self.book.notes[index].modified == 0 {
                self.remove_note(index);
            } else if self.trash && !restore {
                self.edits.push(Edit::Delete(stored));
                self.remove_note(index);
            } else {
                self.hide_window(index);
                let placement = &mut self.book.notes[index].placement;
                placement.trashed = !restore;
                placement.archived = false;
                self.edits.push(Edit::Place(stored, *placement));
            }
        }
        if self.book.notes.is_empty() {
            self.insert_blank(true);
        }
        let save = if before != self.edits.len() { self.changed() } else { Task::none() };
        let select = self.select_in_list(self.visible().first().copied().unwrap_or(0));
        self.show_list = true;
        Task::batch([save, select])
    }

    pub(super) fn list_indices(&self) -> Vec<usize> {
        let mut indices: Vec<_> =
            (0..self.book.notes.len()).filter(|&i| self.in_folder(i)).collect();
        indices.sort_by_key(|&i| {
            let placement = self.book.notes[i].placement;
            (!placement.pinned, placement.rank)
        });
        indices
    }

    pub(super) fn visible(&self) -> Vec<usize> {
        let query = self.query.trim().to_lowercase();
        let i18n = desktop_i18n::I18n::new(self.main.table.locale);
        self.list_indices()
            .into_iter()
            .filter(|&i| view::matches(&self.book.notes[i], &query, i18n))
            .collect()
    }

    pub(super) fn select_in_list(&mut self, preferred: usize) -> Task<Message> {
        let index = if self.in_folder(preferred) {
            preferred
        } else {
            self.list_indices().first().copied().unwrap_or(preferred)
        };
        self.select(index)
    }

    pub(super) fn list_action(&mut self, action: &Action) -> Option<Task<Message>> {
        let task = match *action {
            Action::Batch(command) => {
                self.menu = None;
                self.pressed = None;
                self.main.confirmation = None;
                let visible = self.visible();
                let indices = self.batch.update(command, &visible);
                self.delete_notes(indices)
            }
            Action::Restore(index) if self.trash => self.move_or_remove(vec![index], true),
            Action::BatchRestore if self.trash => {
                let visible = self.visible();
                let targets = self.batch.take(&visible);
                self.move_or_remove(targets, true)
            }
            Action::BatchPin(_)
            | Action::BatchArchive
            | Action::ListPin(_)
            | Action::Archive(_)
                if self.trash =>
            {
                Task::none()
            }
            Action::BatchPin(_) | Action::BatchArchive => {
                let visible = self.visible();
                let targets = self.batch.take(&visible);
                let pin = match *action {
                    Action::BatchPin(pin) => Some(pin),
                    _ => None,
                };
                self.place_notes(targets, pin)
            }
            Action::ListMenu(menu) => {
                if let Some((index, _)) = menu {
                    self.batch.right_click(index);
                }
                self.pressed = None;
                self.menu = menu;
                Task::none()
            }
            #[cfg(not(target_arch = "wasm32"))]
            Action::DesktopRow(index) => {
                self.menu = None;
                self.pressed = None;
                if index < self.book.notes.len() && !self.trash && self.in_folder(index) {
                    self.toggle_window(index)
                } else {
                    Task::none()
                }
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
                Some(source) if !self.trash => self.reorder(source, index),
                Some(_) => Task::none(),
                None => Task::none(),
            },
            Action::BrowseMain | Action::BrowseArchive | Action::BrowseTrash => {
                self.batch.reset();
                self.menu = None;
                self.pressed = None;
                self.query.clear();
                self.archive = matches!(action, Action::BrowseArchive) && !self.archive;
                self.trash = matches!(action, Action::BrowseTrash) && !self.trash;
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
                let placement = self.book.notes.get(index)?.placement;
                let pin = matches!(action, Action::ListPin(_)).then_some(!placement.pinned);
                self.place_notes(vec![index], pin)
            }
            _ => {
                self.menu = None;
                self.pressed = None;
                return None;
            }
        };
        Some(task)
    }

    fn place_notes(&mut self, targets: Vec<usize>, pin: Option<bool>) -> Task<Message> {
        self.menu = None;
        self.batch.reset();
        let mut tasks = Vec::new();
        let mut stored = 0;
        let mut start = 0;
        // Commit drafts in ascending order. Moving a draft to the front leaves later indices intact.
        for index in targets.into_iter().rev() {
            stored += self.book.notes[start..index].iter().filter(|n| n.modified != 0).count();
            start = index + 1;
            let note = &mut self.book.notes[index];
            if let Some(pin) = pin {
                note.placement.pinned = pin;
            } else {
                note.placement.archived = !note.placement.archived;
            }
            if note.modified == 0 {
                tasks.push(self.commit(index, None));
            } else {
                self.edits.push(Edit::Place(stored, note.placement));
            }
            stored += 1;
        }
        if start != 0 {
            tasks.push(self.changed());
            if pin.is_none() && !self.in_folder(self.main.selected) {
                tasks.push(
                    self.select_in_list(
                        self.visible().first().copied().unwrap_or(self.main.selected),
                    ),
                );
                self.show_list = true;
            }
        }
        Task::batch(tasks)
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
