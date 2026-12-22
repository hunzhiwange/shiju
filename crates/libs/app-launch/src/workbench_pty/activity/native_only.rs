use super::{Osc7501State, ProgramStatus, Snapshot};

// @minimax-ai/code 0.7.6, chunks/launcher-YPJKYUCJ.js. Restrict the shared OSC
// parser to this reporter's wire format before it replaces a previous report.
pub(super) fn mcode_report(payload: &str, terminator: u8) -> bool {
    terminator == b'\\'
        && matches!(
            payload,
            "state=idle:app=mcode"
                | "state=working:app=mcode"
                | "state=blocked:kind=permission:app=mcode"
                | "state=blocked:kind=question:app=mcode"
                | "state=blocked:kind=auth:app=mcode"
                | "state=done:app=mcode"
                | "state=error:app=mcode"
        )
}

pub(super) fn mcode(snapshot: &Snapshot<'_>) -> Option<ProgramStatus> {
    snapshot.osc7501().and_then(Osc7501State::status)
}

#[cfg(test)]
#[path = "mcode_dsh_tests.rs"]
mod tests;
