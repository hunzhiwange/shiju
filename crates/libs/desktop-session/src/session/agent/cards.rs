use std::{collections::HashMap, sync::Arc};
use vw_api_session::{
    CollaborationAction, CollaborationSnapshot as Snapshot, CollaborationStatus as Status,
};

#[derive(Clone, Debug, Default)]
pub struct CollaborationCards {
    pub rows: HashMap<String, Card>,
    pub generation: u64,
    pub history_request: u64,
}

#[derive(Clone, Debug)]
pub struct Card {
    pub snapshot: Arc<Snapshot>,
    pub expanded: bool,
    pub stopping: bool,
    pub unavailable: bool,
    pub report: Option<String>,
    pub revision: u64,
    pub reading: u64,
}

impl Card {
    pub fn terminal(&self) -> bool {
        matches!(
            self.snapshot.run.status,
            Status::Succeeded
                | Status::Failed
                | Status::Blocked
                | Status::Cancelled
                | Status::Interrupted
        )
    }

    pub fn stop_target(&self) -> Option<(&str, u64)> {
        let run = &self.snapshot.run;
        (!self.unavailable
            && !self.stopping
            && !self.terminal()
            && run.actions.contains(&CollaborationAction::Stop))
        .then_some((&run.run_id, run.seq))
    }
}

impl CollaborationCards {
    pub fn reset(&mut self) {
        self.rows.clear();
        self.generation = self.generation.wrapping_add(1);
    }

    pub fn merge(
        &mut self,
        parent: &str,
        snapshot: Arc<Snapshot>,
        authorized_detail: bool,
    ) -> bool {
        let run = &snapshot.run;
        if run.parent_session_id != parent || run.parent_message_id.is_empty() || run.seq == 0 {
            return false;
        }
        let turn = run.parent_message_id.clone();
        if let Some(card) = self.rows.get_mut(&turn) {
            let old = &card.snapshot.run;
            if old.run_id != run.run_id
                || old.request_id != run.request_id
                || old.seq > run.seq
                || (old.seq == run.seq
                    && (!authorized_detail
                        || old.status != run.status
                        || (!card.unavailable && card.snapshot == snapshot)))
                || (card.terminal() && old.status != run.status)
            {
                return false;
            }
            if run.seq > old.seq {
                let mut view = session_ui_types::CollaborationView::default();
                view.apply_snapshot((*card.snapshot).clone());
                if view.apply_snapshot((*snapshot).clone())
                    == session_ui_types::CollaborationUpdate::Ignored
                {
                    return false;
                }
            }
            card.unavailable = false;
            card.snapshot = snapshot;
            card.revision = card.revision.wrapping_add(1);
            card.report = None;
            if card.terminal() {
                card.stopping = false;
            }
        } else {
            self.rows.insert(
                turn,
                Card {
                    revision: run.seq,
                    reading: 0,
                    unavailable: false,
                    snapshot,
                    expanded: false,
                    stopping: false,
                    report: None,
                },
            );
        }
        true
    }
}
