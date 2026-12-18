use super::{ProgramStatus, Snapshot};

pub(super) fn detect(_app_id: &str, _snapshot: &Snapshot<'_>) -> Option<ProgramStatus> {
    None
}
