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
    ShiJu = 13,
    Copilot = 14,
    Cursor = 15,
    Droid = 16,
    Auggie = 17,
    Autohand = 18,
    MiMoCode = 19,
    Qoder = 20,
    Trae = 21,
    Nova = 22,
    DimCode = 23,
    Dirac = 24,
    Aionrs = 25,
    Amp = 26,
    CodeBuddy = 27,
    CortexCode = 28,
    Goose = 29,
    Harn = 30,
    Iflow = 31,
    Junie = 32,
    KiloCode = 33,
    Kiro = 34,
    Poolside = 35,
    Qwen = 36,
    Sigit = 37,
    Snow = 38,
    Stakpak = 39,
    Vibe = 40,
    VtCode = 41,
}

impl KnownApp {
    pub(super) const COUNT: usize = Self::VtCode as usize + 1;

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
            "shiju" => Some(Self::ShiJu),
            "copilot" => Some(Self::Copilot),
            "cursor" => Some(Self::Cursor),
            "droid" => Some(Self::Droid),
            "auggie" => Some(Self::Auggie),
            "autohand" => Some(Self::Autohand),
            "mimo-code" => Some(Self::MiMoCode),
            "qoder" => Some(Self::Qoder),
            "trae" => Some(Self::Trae),
            "nova" => Some(Self::Nova),
            "dimcode" => Some(Self::DimCode),
            "dirac" => Some(Self::Dirac),
            "aionrs" => Some(Self::Aionrs),
            "amp" => Some(Self::Amp),
            "codebuddy" => Some(Self::CodeBuddy),
            "cortex-code" => Some(Self::CortexCode),
            "goose" => Some(Self::Goose),
            "harn" => Some(Self::Harn),
            "iflow" => Some(Self::Iflow),
            "junie" => Some(Self::Junie),
            "kilocode" => Some(Self::KiloCode),
            "kiro" => Some(Self::Kiro),
            "poolside" => Some(Self::Poolside),
            "qwen" => Some(Self::Qwen),
            "sigit" => Some(Self::Sigit),
            "snow" => Some(Self::Snow),
            "stakpak" => Some(Self::Stakpak),
            "vibe" => Some(Self::Vibe),
            "vtcode" => Some(Self::VtCode),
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

pub(super) struct StabilityTable {
    entries: [AppStability; KnownApp::COUNT],
}

impl Default for StabilityTable {
    fn default() -> Self {
        Self { entries: [AppStability::default(); KnownApp::COUNT] }
    }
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
