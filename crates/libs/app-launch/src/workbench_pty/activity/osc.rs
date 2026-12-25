use super::super::ProgramStatus;

const TITLE_LIMIT: usize = 1024;
const OSC7501_LIMIT: usize = 4096;
const OSC9_4_LIMIT: usize = 64;
const MAX_TRACKED_APPS: usize = 64;
const MAX_APP_NAME_LEN: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum Osc7501State {
    Reported(ProgramStatus),
    Cleared,
}

impl Osc7501State {
    pub(in super::super) fn status(self) -> Option<ProgramStatus> {
        match self {
            Self::Reported(status) => Some(status),
            Self::Cleared => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum OscProgress {
    InProgress,
    Error,
    Paused,
}

#[derive(Clone, Copy, Default)]
enum Sequence {
    #[default]
    Text,
    Escape,
    Command,
    Osc9Subcommand,
    Osc9Semicolon,
    Payload(OscCommand),
    PayloadEscape(OscCommand),
    Discard,
    DiscardEscape,
}

#[derive(Clone, Copy)]
enum OscCommand {
    Title,
    ProgramStatus,
    Progress,
}

impl OscCommand {
    fn limit(self) -> usize {
        match self {
            Self::Title => TITLE_LIMIT,
            Self::ProgramStatus => OSC7501_LIMIT,
            Self::Progress => OSC9_4_LIMIT,
        }
    }
}

fn osc_aliases(app_id: &str) -> &'static [&'static str] {
    match app_id {
        "agy" => &["antigravity", "agy"],
        "kimi" => &["kimi-code", "kimi"],
        "mimo-code" => &["mimo-code", "mimo"],
        "cursor" => &["cursor", "cursor-agent"],
        "dimcode" => &["dimcode", "dim"],
        "trae" => &["trae", "traecli"],
        "kiro" => &["kiro", "kiro-cli"],
        "kilocode" => &["kilocode", "kilo"],
        "poolside" => &["poolside", "pool"],
        _ => &[],
    }
}

struct AppEntry {
    app: String,
    state: Osc7501State,
    settle_epoch: u64,
}

// Preserve wire distinctions lost when mapping OSC 9;4 to display states.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum ProgressKind {
    #[default]
    Other,
    GrokIndeterminate,
    Spinner,
    SpinnerEmpty,
    SpinnerZero,
    WaitingAtEnd,
}

#[derive(Default)]
pub(super) struct OscTracker {
    title: Option<String>,
    apps: Vec<AppEntry>,
    osc9_4: Option<OscProgress>,
    progress_kind: ProgressKind,
    progress_epoch: u64,
    next_epoch: u64,
    global_settle_epoch: u64,
    sequence: Sequence,
    payload: Vec<u8>,
}

impl OscTracker {
    pub(super) fn observe(&mut self, output: &[u8]) {
        use Sequence::{
            Command, Discard, DiscardEscape, Escape, Osc9Semicolon, Osc9Subcommand, Payload,
            PayloadEscape, Text,
        };

        for &byte in output {
            self.sequence = match (self.sequence, byte) {
                (Payload(command), 0x07) | (PayloadEscape(command), b'\\') => {
                    self.finish(command, byte);
                    self.payload.clear();
                    Text
                }
                (Discard, 0x07) | (DiscardEscape, b'\\') => Text,
                (_, 0x18 | 0x1a) => {
                    self.payload.clear();
                    Text
                }
                (Payload(command), 0x1b) => PayloadEscape(command),
                (Discard, 0x1b) => DiscardEscape,
                (Text | Escape, 0x1b) => Escape,
                (Command | Osc9Subcommand | Osc9Semicolon, 0x1b) => {
                    self.payload.clear();
                    DiscardEscape
                }
                (Escape | PayloadEscape(_) | DiscardEscape, b']') => {
                    self.payload.clear();
                    Command
                }
                (PayloadEscape(_) | DiscardEscape, 0x1b) => {
                    self.payload.clear();
                    Escape
                }
                (PayloadEscape(_) | DiscardEscape, _) => {
                    self.payload.clear();
                    Text
                }
                (Command, b'0'..=b'9') => {
                    if self.payload.len() < 4 {
                        self.payload.push(byte);
                        Command
                    } else {
                        self.payload.clear();
                        Discard
                    }
                }
                (Command, b';') => {
                    let next = match self.payload.as_slice() {
                        b"0" | b"2" => Payload(OscCommand::Title),
                        b"7501" => Payload(OscCommand::ProgramStatus),
                        b"9" => Osc9Subcommand,
                        _ => Discard,
                    };
                    self.payload.clear();
                    next
                }
                (Command, 0x07) => {
                    self.payload.clear();
                    Text
                }
                (Command, _) => {
                    self.payload.clear();
                    Discard
                }
                (Osc9Subcommand, b'4') => Osc9Semicolon,
                (Osc9Subcommand, 0x07) => Text,
                (Osc9Subcommand, _) => Discard,
                (Osc9Semicolon, b';') => {
                    self.payload.clear();
                    Payload(OscCommand::Progress)
                }
                (Osc9Semicolon, 0x07) => Text,
                (Osc9Semicolon, _) => Discard,
                (Payload(command), _) => {
                    if self.payload.len() < command.limit() {
                        self.payload.push(byte);
                        Payload(command)
                    } else {
                        self.payload.clear();
                        Discard
                    }
                }
                (Discard, _) => Discard,
                (Text | Escape, _) => Text,
            };
        }
    }

    pub(super) fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    pub(super) fn osc7501_for_app_id(&self, app_id: &str) -> Option<Osc7501State> {
        match osc_aliases(app_id) {
            [] => self.osc7501_raw(app_id),
            aliases => aliases.iter().find_map(|name| self.osc7501_raw(name)),
        }
    }

    pub(super) fn osc7501_raw(&self, osc_app: &str) -> Option<Osc7501State> {
        self.apps.iter().find(|entry| entry.app == osc_app).map(|entry| entry.state)
    }

    #[cfg(test)]
    pub(super) fn osc9_4(&self) -> Option<OscProgress> {
        self.osc9_4
    }

    pub(super) fn progress_for(&self, app_id: &str) -> Option<OscProgress> {
        use ProgressKind::*;
        match (app_id, self.progress_kind) {
            ("copilot", SpinnerZero) | ("droid", SpinnerEmpty) => self.osc9_4,
            ("dimcode", Spinner | SpinnerZero | SpinnerEmpty | WaitingAtEnd) => self.osc9_4,
            ("grokbuild", GrokIndeterminate) => self.osc9_4,
            ("pi" | "kimi" | "omp", kind) if kind != GrokIndeterminate => self.osc9_4,
            _ => None,
        }
    }

    pub(super) fn has_strong_working(&self, app_id: &str) -> bool {
        matches!(
            self.osc7501_for_app_id(app_id),
            Some(Osc7501State::Reported(ProgramStatus::Working))
        ) || matches!(self.progress_for(app_id), Some(OscProgress::InProgress))
    }

    pub(super) fn settle_epoch_for(&self, app_id: &str) -> u64 {
        let app_epoch = match osc_aliases(app_id) {
            [] => self.entry_epoch(app_id),
            aliases => aliases.iter().map(|name| self.entry_epoch(name)).max().unwrap_or(0),
        };
        let epoch = self.global_settle_epoch.max(app_epoch);
        match app_id {
            "grokbuild" | "pi" | "kimi" | "omp" | "copilot" | "droid" | "dimcode" => {
                epoch.max(self.progress_epoch)
            }
            _ => epoch,
        }
    }

    fn entry_epoch(&self, osc_app: &str) -> u64 {
        self.apps.iter().find(|entry| entry.app == osc_app).map_or(0, |entry| entry.settle_epoch)
    }

    fn bump_epoch(&mut self) -> u64 {
        self.next_epoch += 1;
        self.next_epoch
    }

    fn finish(&mut self, command: OscCommand, terminator: u8) {
        let Some(payload) = std::str::from_utf8(&self.payload).ok() else {
            return;
        };
        match command {
            OscCommand::Title => {
                self.title = (!payload.trim().is_empty()).then(|| payload.to_owned());
            }
            OscCommand::ProgramStatus => {
                let payload = payload.to_owned();
                self.report_7501(&payload, terminator);
            }
            OscCommand::Progress => {
                let payload = payload.to_owned();
                self.report_9_4(&payload);
            }
        }
    }

    fn report_7501(&mut self, payload: &str, terminator: u8) {
        let mut app = "";
        let mut state = "";
        for field in payload.split(':') {
            match field.split_once('=') {
                Some(("id", _)) => return,
                Some(("app", value)) => app = value,
                Some(("state", value)) => state = value,
                _ => {}
            }
        }
        if state == "clear" {
            let epoch = self.bump_epoch();
            if app.is_empty() {
                for entry in &mut self.apps {
                    entry.state = Osc7501State::Cleared;
                    entry.settle_epoch = epoch;
                }
                self.global_settle_epoch = epoch;
            } else if valid_app_name(app) {
                self.upsert_app(app, Osc7501State::Cleared, Some(epoch));
            }
            return;
        }

        if app == "mcode" && !super::native_only::mcode_report(payload, terminator) {
            return;
        }
        if !valid_app_name(app) {
            return;
        }
        let status = match state {
            "idle" | "done" | "error" => ProgramStatus::Idle,
            "working" => ProgramStatus::Working,
            "blocked" => ProgramStatus::Blocked,
            _ => return,
        };
        let settle = (status != ProgramStatus::Working).then(|| self.bump_epoch());
        self.upsert_app(app, Osc7501State::Reported(status), settle);
    }

    fn upsert_app(&mut self, app: &str, state: Osc7501State, settle_epoch: Option<u64>) {
        if let Some(entry) = self.apps.iter_mut().find(|entry| entry.app == app) {
            entry.state = state;
            if let Some(epoch) = settle_epoch {
                entry.settle_epoch = epoch;
            }
            return;
        }
        if self.apps.len() >= MAX_TRACKED_APPS {
            let evict_idx = self
                .apps
                .iter()
                .position(|entry| matches!(entry.state, Osc7501State::Cleared))
                .unwrap_or(0);
            self.apps.remove(evict_idx);
        }
        self.apps.push(AppEntry {
            app: app.to_owned(),
            state,
            settle_epoch: settle_epoch.unwrap_or(0),
        });
    }

    fn report_9_4(&mut self, payload: &str) {
        let (state, progress) = payload.split_once(';').unwrap_or((payload, ""));
        // GrokBuild emits -1 for indeterminate progress on supported terminals.
        let indeterminate = state == "1" && progress == "-1";
        if !indeterminate
            && !progress.is_empty()
            && (!progress.bytes().all(|b| b.is_ascii_digit())
                || !matches!(progress.parse::<u8>(), Ok(0..=100)))
        {
            return;
        }
        let value = match state {
            "0" => None,
            "1" if progress.is_empty() => return,
            "1" | "3" => Some(OscProgress::InProgress),
            "2" => Some(OscProgress::Error),
            "4" => Some(OscProgress::Paused),
            _ => return,
        };
        if value != Some(OscProgress::InProgress) {
            self.progress_epoch = self.bump_epoch();
        }
        self.progress_kind = match payload {
            "1;-1" => ProgressKind::GrokIndeterminate,
            "3" => ProgressKind::Spinner,
            "3;" => ProgressKind::SpinnerEmpty,
            "3;0" => ProgressKind::SpinnerZero,
            "4;100" => ProgressKind::WaitingAtEnd,
            _ => ProgressKind::Other,
        };
        self.osc9_4 = value;
    }
}

fn valid_app_name(app: &str) -> bool {
    (1..=MAX_APP_NAME_LEN).contains(&app.len())
        && app.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}
