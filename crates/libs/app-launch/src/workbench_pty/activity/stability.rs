use std::time::{Duration, Instant};

use super::super::ProgramStatus;

const WORKING_HOLD_WINDOW: Duration = Duration::from_millis(700);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum KnownApp {
    OpenCode = 0,
    Agy = 1,
    Claude = 2,
    Codex = 3,
    Gemini = 4,
    GrokBuild = 5,
    Hermes = 6,
    Pi = 7,
    Kimi = 8,
    Omp = 9,
    OpenClaw = 10,
    Mcode = 11,
    Dsh = 12,
}

impl KnownApp {
    pub(super) const COUNT: usize = 13;

    pub(super) fn from_id(app_id: &str) -> Option<Self> {
        match app_id {
            "opencode" => Some(Self::OpenCode),
            "agy" => Some(Self::Agy),
            "claude" => Some(Self::Claude),
            "codex" => Some(Self::Codex),
            "gemini" => Some(Self::Gemini),
            "grokbuild" => Some(Self::GrokBuild),
            "hermes" => Some(Self::Hermes),
            "pi" => Some(Self::Pi),
            "kimi" => Some(Self::Kimi),
            "omp" => Some(Self::Omp),
            "openclaw" => Some(Self::OpenClaw),
            "mcode" => Some(Self::Mcode),
            "dsh" => Some(Self::Dsh),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
struct WorkingHold {
    observed_at: Instant,
    changed_at: Option<Instant>,
    osc_epoch: u64,
}

#[derive(Clone, Copy, Default)]
struct AppStability {
    weak_working: Option<WorkingHold>,
}

#[derive(Default)]
pub(super) struct StabilityTable {
    entries: [AppStability; KnownApp::COUNT],
}

impl StabilityTable {
    // Start once on the first invalidation after positive evidence. Neither
    // additional fragments nor late readers can move the deadline.
    pub(super) fn invalidate(&mut self, now: Instant) {
        for slot in &mut self.entries {
            if let Some(hold) = &mut slot.weak_working {
                hold.changed_at.get_or_insert(now.max(hold.observed_at));
            }
        }
    }

    pub(super) fn resolve(
        &mut self,
        app: KnownApp,
        raw: Option<ProgramStatus>,
        strong_working: bool,
        osc_epoch: u64,
        now: Instant,
    ) -> Option<ProgramStatus> {
        let slot = &mut self.entries[app as usize];
        match raw {
            Some(ProgramStatus::Working) => {
                if strong_working {
                    slot.weak_working = None;
                } else {
                    slot.weak_working = Some(WorkingHold {
                        observed_at: now,
                        changed_at: None,
                        osc_epoch,
                    });
                }
                Some(ProgramStatus::Working)
            }
            Some(status @ (ProgramStatus::Idle | ProgramStatus::Blocked)) => {
                slot.weak_working = None;
                Some(status)
            }
            None => {
                let hold = slot.weak_working?;
                let since = hold.changed_at.unwrap_or(hold.observed_at);
                if hold.osc_epoch != osc_epoch
                    || now.saturating_duration_since(since) >= WORKING_HOLD_WINDOW
                {
                    slot.weak_working = None;
                    None
                } else {
                    Some(ProgramStatus::Working)
                }
            }
        }
    }
}
