use std::{
    io::Write,
    path::Path,
    time::{Duration, Instant},
};

use crate::{
    host,
    request::LaunchMaterial,
    workbench_pty::{ProgramStatus, PtyAttachment, PtySize, WorkbenchPty},
};

use super::super::ActivityTracker;

const WIDE_SIZE: PtySize = PtySize { rows: 24, cols: 90 };
const NARROW_SIZE: PtySize = PtySize { rows: 24, cols: 48 };

struct LivePty {
    _root: tempfile::TempDir,
    pty: WorkbenchPty,
    attachment: PtyAttachment,
    tx: std::fs::File,
    observed: Vec<u8>,
    seq: u16,
}

impl LivePty {
    fn spawn(size: PtySize) -> Self {
        let root = tempfile::tempdir().unwrap();
        let cwd = root.path().canonicalize().unwrap();
        let fifo = cwd.join("frames.fifo");
        let c_fifo = std::ffi::CString::new(fifo.to_str().unwrap()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(c_fifo.as_ptr(), 0o600) }, 0);

        let cmd = build_cat_command(&cwd, &fifo);
        let pty = WorkbenchPty::spawn(cmd, root.path(), size).unwrap();
        let attachment = pty.attach(0).unwrap();
        let tx = std::fs::OpenOptions::new().write(true).open(&fifo).unwrap();
        Self { _root: root, pty, attachment, tx, observed: Vec::new(), seq: 0 }
    }

    fn emit(&mut self, frame: &str, marker: &str) {
        self.seq = self.seq.wrapping_add(1);
        let fence = format!("{marker}\x1b[38;2;1;{};{}m\x1b[39m", self.seq >> 8, self.seq & 0xff);
        let before = self.observed.len();
        let payload = format!("{frame}{fence}");
        self.tx.write_all(payload.as_bytes()).unwrap();
        self.tx.flush().unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while !self.observed[before..].ends_with(fence.as_bytes()) {
            let rem = deadline.saturating_duration_since(Instant::now());
            assert!(!rem.is_zero(), "timed out waiting for PTY frame fence {:?}", self.seq);
            let out = self.pty.read(&mut self.attachment, rem).unwrap();
            self.observed.extend(out.bytes);
        }
    }

    fn resize(&self, size: PtySize) {
        self.pty.resize(&self.attachment, size).unwrap();
    }

    fn status(&self, app_id: &str) -> Option<ProgramStatus> {
        self.pty.program_status(app_id)
    }
}

fn build_cat_command(cwd: &Path, fifo: &Path) -> std::process::Command {
    host::command(
        LaunchMaterial {
            program: "/bin/cat".into(),
            cwd: cwd.to_path_buf(),
            args: vec![fifo.to_string_lossy().into_owned()],
            skip_permissions: false,
        },
        cwd,
        &[],
    )
    .unwrap()
}

#[test]
fn cli_workbench_activity_gemini_grokbuild_hermes_live_turns() {
    use ProgramStatus::{Blocked, Idle, Working};

    // 1. Active turn frames for all three CLIs must report Working (initial failure target).
    let mut gemini_active = LivePty::spawn(WIDE_SIZE);
    gemini_active.emit(
        "\x1b]0;\u{2726}  Working\u{2026} (shiju)                                                        \x07\
         \x1b[2J\x1b[20;1H\u{280b} Thinking... (esc to cancel, 3s)\
         \x1b[22;1H *   Type your message or @path/to/file\
         \x1b[24;1H ~/shiju                                      gemini-2.5-pro (98% context left)",
        "\x1b[24;80H",
    );
    assert_eq!(gemini_active.status("gemini"), Some(Working));

    let mut grok_active = LivePty::spawn(WIDE_SIZE);
    grok_active.emit(
        "\x1b]0;\u{280b} Responding \u{00b7} grok\x07\
         \x1b[?1049h\x1b[2J\x1b[21;1H \u{280b} Responding\u{2026} \u{2502} Grok 4.6 \u{2502} 14% ctx [stop]\
         \x1b[23;1H > Type a message...",
        "\x1b[23;21H",
    );
    assert_eq!(grok_active.status("grokbuild"), Some(Working));
    assert_eq!(grok_active.status("grok"), None);

    let mut hermes_active = LivePty::spawn(WIDE_SIZE);
    hermes_active.emit(
        "\x1b]0;\u{23f3} audit \u{00b7} claude-sonnet-4-5 \u{00b7} ~/shiju\x07\
         \x1b[?1049h\x1b[2J\x1b[22;1H \u{2500} (\u{25d4}_\u{25d4}) pondering \u{00b7} 4s \u{2502} claude-sonnet-4-5 \u{2502} [\u{2588}\u{2588}\u{2591}\u{2591}\u{2591}\u{2591}\u{2591}\u{2591}\u{2591}\u{2591}] 20%\
         \x1b[23;1H \u{276f}  Ctrl+C to interrupt\u{2026}",
        "\x1b[23;25H",
    );
    assert_eq!(hermes_active.status("hermes"), Some(Working));

    // 2. Gemini full two-turn lifecycle: Idle -> Working -> Blocked -> Working -> Idle -> Turn 2 -> Cancel -> Idle.
    let mut gemini = LivePty::spawn(WIDE_SIZE);
    gemini.emit(
        "\x1b]0;\u{25c7}  Ready (shiju)                                                          \x07\
         \x1b[2J\x1b[21;1H\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\
         \x1b[22;1H *   Type your message or @path/to/file\
         \x1b[24;1H ~/shiju                                      gemini-2.5-pro (99% context left)",
        "\x1b[22;5H",
    );
    assert_eq!(gemini.status("gemini"), Some(Idle));

    gemini.emit(
        "\x1b]0;\u{2726}  Inspecting files (shiju)                                               \x07\
         \x1b[2J\x1b[20;1H\u{2819} Inspecting files (esc to cancel, 5s)\
         \x1b[22;1H *   Type your message or @path/to/file\
         \x1b[24;1H ~/shiju                                      gemini-2.5-pro (97% context left)",
        "\x1b[22;5H",
    );
    assert_eq!(gemini.status("gemini"), Some(Working));

    gemini.emit(
        "\x1b]0;\u{270b}  Action Required (shiju)                                                \x07\
         \x1b[2J\x1b[18;1H\u{256d}\u{2500} Answer Questions \u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{256e}\
         \x1b[19;1H\u{2502} Which target module should we update? \u{2502}\
         \x1b[20;1H\u{2502} \u{25cf} 1. app-launch                       \u{2502}\
         \x1b[21;1H\u{2502} \u{25cb} 2. vw-agent                         \u{2502}\
         \x1b[23;1H  Enter to submit \u{00b7} Tab/Shift+Tab to edit answers \u{00b7} Esc to cancel",
        "\x1b[23;66H",
    );
    assert_eq!(gemini.status("gemini"), Some(Blocked));

    gemini.emit(
        "\x1b]0;\u{23f2}  Working\u{2026} (shiju)                                                       \x07\
         \x1b[2J\x1b[20;1H\u{2838} Applying patch (esc to cancel, 12s)\
         \x1b[22;1H *   Type your message or @path/to/file\
         \x1b[24;1H ~/shiju                                      gemini-2.5-pro (95% context left)",
        "\x1b[22;5H",
    );
    assert_eq!(gemini.status("gemini"), Some(Working));

    gemini.emit(
        "\x1b]0;\u{25c7}  Ready (shiju)                                                          \x07\
         \x1b[2J\x1b[18;1H\u{2726} Patch applied cleanly.\
         \x1b[22;1H *   Type your message or @path/to/file\
         \x1b[24;1H ~/shiju                                      gemini-2.5-pro (94% context left)",
        "\x1b[22;5H",
    );
    assert_eq!(gemini.status("gemini"), Some(Idle));

    // Turn 2 -> user cancels with Esc -> returns to Idle.
    gemini.emit(
        "\x1b]0;\u{2726}  Working\u{2026} (shiju)                                                       \x07\
         \x1b[2J\x1b[20;1H\u{280b} Thinking... (esc to cancel, 1s)\
         \x1b[22;1H *   Type your message or @path/to/file",
        "\x1b[22;5H",
    );
    assert_eq!(gemini.status("gemini"), Some(Working));
    gemini.emit(
        "\x1b]0;\u{25c7}  Ready (shiju)                                                          \x07\
         \x1b[2J\x1b[19;1HRequest cancelled.\
         \x1b[22;1H *   Type your message or @path/to/file\
         \x1b[24;1H ~/shiju                                      ? for shortcuts",
        "\x1b[22;5H",
    );
    assert_eq!(gemini.status("gemini"), Some(Idle));

    // 3. Grok Build ("grokbuild") full two-turn lifecycle + OSC 9;4 + Blocked question/permission -> Idle.
    let mut grok = LivePty::spawn(WIDE_SIZE);
    grok.emit(
        "\x1b]0;grok\x07\x1b[?1049h\x1b[2J\
         \x1b[22;1H shiju \u{2502} Grok 4.6 \u{2502} 8% ctx \u{2502} agent idle\
         \x1b[23;1H > Type a message...",
        "\x1b[23;21H",
    );
    assert_eq!(grok.status("grokbuild"), Some(Idle));
    assert_eq!(grok.status("grok"), None);

    grok.emit(
        "\x1b]9;4;1;25\x07\x1b]0;\u{2819} Running tool \u{00b7} grok\x07\
         \x1b[2J\x1b[22;1H \u{2819} Running\u{2026} \u{2502} Grok 4.6 \u{2502} 10% ctx [send to bg] [stop]\
         \x1b[23;1H > Type a message...",
        "\x1b[23;21H",
    );
    assert_eq!(grok.status("grokbuild"), Some(Working));

    grok.emit(
        "\x1b]9;4;4;25\x07\x1b]0;\u{26a0} Action Required \u{00b7} grok\x07\
         \x1b[2J\x1b[19;1H Which crate should own the parser?\
         \x1b[20;1H \u{276f} 1. app-launch\
         \x1b[21;1H   2. Other (type your own answer)\
         \x1b[23;1H \u{2191}/\u{2193} navigate \u{00b7} \u{2190}/\u{2192} question \u{00b7} enter confirm \u{00b7} esc cancel",
        "\x1b[23;58H",
    );
    assert_eq!(grok.status("grokbuild"), Some(Blocked));

    grok.emit(
        "\x1b]9;4;1;70\x07\x1b]0;\u{2838} Responding \u{00b7} grok\x07\
         \x1b[2J\x1b[22;1H \u{2838} Responding\u{2026} \u{2502} Grok 4.6 \u{2502} 15% ctx [stop]\
         \x1b[23;1H > Type a message...",
        "\x1b[23;21H",
    );
    assert_eq!(grok.status("grokbuild"), Some(Working));

    grok.emit(
        "\x1b]9;4;0;0\x07\x1b]0;grok\x07\
         \x1b[2J\x1b[18;1HWorked for 6s\
         \x1b[22;1H shiju \u{2502} Grok 4.6 \u{2502} 16% ctx \u{2502} agent idle\
         \x1b[23;1H > Type a message...",
        "\x1b[23;21H",
    );
    assert_eq!(grok.status("grokbuild"), Some(Idle));

    // Turn 2 -> user cancels via Ctrl+C -> Idle.
    grok.emit(
        "\x1b]0;\u{280b} Compacting \u{00b7} grok\x07\
         \x1b[2J\x1b[22;1H \u{280b} Cancelling\u{2026} \u{2502} Grok 4.6 \u{2502} 17% ctx",
        "\x1b[22;40H",
    );
    assert_eq!(grok.status("grokbuild"), Some(Working));
    grok.emit(
        "\x1b]9;4;0;0\x07\x1b]0;grok\x07\
         \x1b[2J\x1b[19;1HInterrupted\
         \x1b[22;1H shiju \u{2502} Grok 4.6 \u{2502} 17% ctx \u{2502} agent idle\
         \x1b[23;1H > Type a message...",
        "\x1b[23;21H",
    );
    assert_eq!(grok.status("grokbuild"), Some(Idle));

    // 4. Hermes ("hermes") full two-turn lifecycle (TUI): Idle -> Working -> Blocked -> Working -> Idle -> Turn 2 Cancel.
    let mut hermes = LivePty::spawn(WIDE_SIZE);
    hermes.emit(
        "\x1b]0;\u{2713} claude-sonnet-4-5 \u{00b7} ~/shiju\x07\
         \x1b[?1049h\x1b[2J\x1b[22;1H \u{2500} ready \u{2502} claude-sonnet-4-5 \u{2502} [\u{2588}\u{2591}\u{2591}\u{2591}\u{2591}\u{2591}\u{2591}\u{2591}\u{2591}\u{2591}] 10%\
         \x1b[23;1H \u{276f}  Ask me anything\u{2026}",
        "\x1b[23;21H",
    );
    assert_eq!(hermes.status("hermes"), Some(Idle));

    hermes.emit(
        "\x1b]0;\u{23f3} refactor \u{00b7} claude-sonnet-4-5 \u{00b7} ~/shiju\x07\
         \x1b[2J\x1b[22;1H \u{2500} (\u{25d4}_\u{25d4}) analyzing \u{00b7} 3s \u{2502} claude-sonnet-4-5 \u{2502} [\u{2588}\u{2588}\u{2591}\u{2591}\u{2591}\u{2591}\u{2591}\u{2591}\u{2591}\u{2591}] 20%\
         \x1b[23;1H \u{276f}  Ctrl+C to interrupt\u{2026}",
        "\x1b[23;25H",
    );
    assert_eq!(hermes.status("hermes"), Some(Working));

    hermes.emit(
        "\x1b]0;\u{26a0} refactor \u{00b7} claude-sonnet-4-5 \u{00b7} ~/shiju\x07\
         \x1b[2J\x1b[18;1H \u{2554}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2557}\
         \x1b[19;1H \u{2551} \u{26a0} approval required \u{00b7} destructive git clean         \u{2551}\
         \x1b[20;1H \u{2551} \u{25b8} 1. Allow once                                     \u{2551}\
         \x1b[21;1H \u{2551} \u{2191}/\u{2193} select \u{00b7} Enter confirm \u{00b7} 1-4 quick pick \u{00b7} Esc/Ctrl+C deny \u{2551}\
         \x1b[22;1H \u{255a}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{2550}\u{255d}\
         \x1b[23;1H \u{2500} (\u{25d4}_\u{25d4}) analyzing \u{00b7} 8s \u{2502} claude-sonnet-4-5",
        "\x1b[23;43H",
    );
    assert_eq!(hermes.status("hermes"), Some(Blocked));

    hermes.emit(
        "\x1b]0;\u{23f3} refactor \u{00b7} claude-sonnet-4-5 \u{00b7} ~/shiju\x07\
         \x1b[2J\x1b[22;1H \u{2500} running\u{2026} \u{2502} claude-sonnet-4-5\
         \x1b[23;1H \u{276f}  Ctrl+C to interrupt\u{2026}",
        "\x1b[23;25H",
    );
    assert_eq!(hermes.status("hermes"), Some(Working));

    hermes.emit(
        "\x1b]0;\u{2713} refactor \u{00b7} claude-sonnet-4-5 \u{00b7} ~/shiju\x07\
         \x1b[2J\x1b[22;1H \u{2500} ready \u{2502} claude-sonnet-4-5\
         \x1b[23;1H \u{276f}  ",
        "\x1b[23;5H",
    );
    assert_eq!(hermes.status("hermes"), Some(Idle));

    // Turn 2 -> user interrupts -> status becomes "interrupted" -> Idle.
    hermes.emit(
        "\x1b]0;\u{23f3} refactor \u{00b7} claude-sonnet-4-5 \u{00b7} ~/shiju\x07\
         \x1b[2J\x1b[22;1H \u{2500} interrupting\u{2026} \u{2502} claude-sonnet-4-5\
         \x1b[23;1H \u{276f}  Ctrl+C to interrupt\u{2026}",
        "\x1b[23;25H",
    );
    assert_eq!(hermes.status("hermes"), Some(Working));
    hermes.emit(
        "\x1b]0;\u{2713} refactor \u{00b7} claude-sonnet-4-5 \u{00b7} ~/shiju\x07\
         \x1b[2J\x1b[22;1H \u{2500} interrupted \u{2502} claude-sonnet-4-5\
         \x1b[23;1H \u{276f}  ",
        "\x1b[23;5H",
    );
    assert_eq!(hermes.status("hermes"), Some(Idle));
}

#[test]
fn cli_workbench_activity_gemini_grokbuild_hermes_screen_fallback_and_narrow_resize() {
    use ProgramStatus::{Blocked, Idle, Working};

    // 1. Gemini with static window title (`dynamicWindowTitle = false`): pure screen fallback + narrow resize.
    let mut gemini = LivePty::spawn(WIDE_SIZE);
    // FolderTrustDialog while startup title says Ready must still report Blocked.
    gemini.emit(
        "\x1b]0;\u{25c7}  Ready (shiju)                                                          \x07\
         \x1b[2J\x1b[18;1HThis folder contains MCP servers.\
         \x1b[20;1H \u{25cf} 1. Trust folder (shiju)\
         \x1b[21;1H \u{25cb} 2. Trust parent folder (code)\
         \x1b[22;1H \u{25cb} 3. Don't trust",
        "\x1b[22;18H",
    );
    assert_eq!(gemini.status("gemini"), Some(Blocked));

    // Switch to static non-dynamic title `Gemini CLI (shiju)`: all states come from screen chrome.
    gemini.emit(
        "\x1b]0;Gemini CLI (shiju)                                                              \x07\
         \x1b[2J\x1b[22;1H >   Type your message or @path/to/file\
         \x1b[24;1H ~/shiju                                      gemini-2.5-pro (99% context left)",
        "\x1b[22;5H",
    );
    assert_eq!(gemini.status("gemini"), Some(Idle));

    // Tool confirmation panel (when user cycled out of YOLO via Ctrl+Y).
    gemini.emit(
        "\x1b[2J\x1b[18;1H\u{256d}\u{2500} ? Edit  src/lib.rs \u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{256e}\
         \x1b[19;1H\u{2502} Apply this change?                \u{2502}\
         \x1b[20;1H\u{2502} \u{25cf} 1. Allow once                   \u{2502}\
         \x1b[21;1H\u{2502} \u{25cb} 2. Allow for this session       \u{2502}\
         \x1b[22;1H\u{2502} \u{25cb} 3. No, suggest changes (esc)    \u{2502}\
         \x1b[23;1H\u{2570}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{256f}",
        "\x1b[23;37H",
    );
    assert_eq!(gemini.status("gemini"), Some(Blocked));

    // Interactive shell waiting for input above InputPrompt.
    gemini.emit(
        "\x1b[2J\x1b[20;1H ! Shell awaiting input (Tab to focus)\
         \x1b[22;1H *   Type your message or @path/to/file\
         \x1b[24;1H ~/shiju                                      YOLO mode",
        "\x1b[22;5H",
    );
    assert_eq!(gemini.status("gemini"), Some(Blocked));

    // Resize terminal narrow (48 cols): LoadingIndicator stacks `(esc to cancel, 9s)` on next row.
    gemini.resize(NARROW_SIZE);
    gemini.emit(
        "\x1b[2J\x1b[20;1H\u{280b} Thinking...\
         \x1b[21;1H(esc to cancel, 9s)\
         \x1b[23;1H *   Type your message or @path/to/file",
        "\x1b[23;5H",
    );
    assert_eq!(gemini.status("gemini"), Some(Working));

    gemini.emit(
        "\x1b[2J\x1b[23;1H *   Type your message or @path/to/file\
         \x1b[24;1H ~/shiju                      ? for shortcuts",
        "\x1b[23;5H",
    );
    assert_eq!(gemini.status("gemini"), Some(Idle));

    // 2. Grok Build screen-only fallback (title disabled) + permission/plan-approval + narrow resize.
    let mut grok = LivePty::spawn(WIDE_SIZE);
    grok.emit(
        "\x1b[2J\x1b[22;1H Grok Build v1.0.24\
         \x1b[23;1H Grok 4.6 \u{00b7} /help for commands",
        "\x1b[23;31H",
    );
    assert_eq!(grok.status("grokbuild"), Some(Idle));

    grok.emit(
        "\x1b[?1049h\x1b[2J\x1b[21;1H \u{25ce} 1 command still running \u{00b7} send a message to interrupt\
         \x1b[23;1H > Type a message...",
        "\x1b[23;21H",
    );
    assert_eq!(grok.status("grokbuild"), Some(Working));

    // Permission modal when user cycled out of always-approve with Shift+Tab.
    grok.emit(
        "\x1b[2J\x1b[19;1H Run bash command `rm -rf target/tmp`?\
         \x1b[20;1H \u{276f} Always allow on all sessions\
         \x1b[21;1H   Allow once\
         \x1b[22;1H   Reject\
         \x1b[24;1H \u{2191}/\u{2193} navigate \u{00b7} enter confirm \u{00b7} esc cancel",
        "\x1b[24;43H",
    );
    assert_eq!(grok.status("grokbuild"), Some(Blocked));

    // Plan approval view (`exit_plan_mode`).
    grok.emit(
        "\x1b[2J\x1b[20;1H Plan preview: refactor activity parser\
         \x1b[23;1H a approve \u{00b7} s request changes \u{00b7} y copy plan \u{00b7} q quit",
        "\x1b[23;54H",
    );
    assert_eq!(grok.status("grokbuild"), Some(Blocked));

    grok.resize(NARROW_SIZE);
    grok.emit(
        "\x1b[2J\x1b[22;1H \u{280b} Verifying\u{2026} [stop]\
         \x1b[23;1H > Type a message...",
        "\x1b[23;21H",
    );
    assert_eq!(grok.status("grokbuild"), Some(Working));

    grok.emit(
        "\x1b[2J\x1b[23;1H > Type a message...",
        "\x1b[23;21H",
    );
    assert_eq!(grok.status("grokbuild"), Some(Idle));

    // 3. Hermes screen-only fallback:
    //    (a) Ink TUI (`hermes chat --tui`) before model title loads (`Hermes`), including Clarify
    //        and outer-frame-only MaskedPrompt (`🔐` / `🔑`), plus narrow resize.
    let mut hermes_tui = LivePty::spawn(WIDE_SIZE);
    hermes_tui.emit(
        "\x1b]0;Hermes\x07\x1b[?1049h\x1b[2J\
         \x1b[22;1H \u{2500} summoning hermes\u{2026} \u{2502} connecting\
         \x1b[23;1H \u{276f}  Ask me anything\u{2026}",
        "\x1b[23;21H",
    );
    assert_eq!(hermes_tui.status("hermes"), Some(Working));

    // ClarifyPrompt choice mode (`$isBlocked` hides `❯` composer).
    hermes_tui.emit(
        "\x1b[2J\x1b[19;1H ask Which transport should this endpoint use?\
         \x1b[20;1H \u{25b8} 1. WebSocket\
         \x1b[21;1H   2. Other (type your answer)\
         \x1b[22;1H \u{2191}/\u{2193} select \u{00b7} Enter confirm \u{00b7} 1-1 quick pick \u{00b7} Esc/Ctrl+C cancel\
         \x1b[23;1H \u{2500} (\u{25d4}_\u{25d4}) pondering \u{00b7} 5s \u{2502} claude-sonnet-4-5",
        "\x1b[23;44H",
    );
    assert_eq!(hermes_tui.status("hermes"), Some(Blocked));

    // MaskedPrompt credential request: match ONLY outer structural frame (`🔑` + `for <ENV_NAME>`).
    hermes_tui.emit(
        "\x1b[2J\x1b[20;1H \u{1f511} Enter skill service key\
         \x1b[21;1H  for EXAMPLE_SERVICE_TOKEN\
         \x1b[22;1H > \
         \x1b[23;1H \u{2500} (\u{25d4}_\u{25d4}) pondering \u{00b7} 9s \u{2502} claude-sonnet-4-5",
        "\x1b[23;44H",
    );
    assert_eq!(hermes_tui.status("hermes"), Some(Blocked));

    hermes_tui.resize(NARROW_SIZE);
    hermes_tui.emit(
        "\x1b[2J\x1b[22;1H \u{2500} running\u{2026} \u{2502} sonnet \u{2502} 18%\
         \x1b[23;1H \u{276f}  Ctrl+C to interrupt\u{2026}",
        "\x1b[23;25H",
    );
    assert_eq!(hermes_tui.status("hermes"), Some(Working));

    hermes_tui.emit(
        "\x1b[2J\x1b[22;1H \u{2500} ready \u{2502} sonnet \u{2502} 18%\
         \x1b[23;1H \u{276f}  ",
        "\x1b[23;5H",
    );
    assert_eq!(hermes_tui.status("hermes"), Some(Idle));

    //    (b) Classic prompt_toolkit REPL (`hermes` launched without `--tui` / without initial prompt).
    let mut hermes_repl = LivePty::spawn(WIDE_SIZE);
    hermes_repl.emit(
        "\x1b[2J\x1b[21;1H \u{2695} claude-sonnet-4-5 \u{00b7} 00m10s \u{00b7} \u{26a0} YOLO\
         \x1b[22;1H\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\
         \x1b[23;1H\u{276f} \
         \x1b[24;1H\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}",
        "\x1b[23;3H",
    );
    assert_eq!(hermes_repl.status("hermes"), Some(Idle));

    hermes_repl.emit(
        "\x1b[2J\x1b[20;1H  Running rg across workspace  (  2.4s)\
         \x1b[21;1H \u{2695} claude-sonnet-4-5 \u{00b7} 00m14s \u{00b7} \u{26a0} YOLO\
         \x1b[22;1H\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\
         \x1b[23;1H\u{2695} \u{276f} \
         \x1b[24;1H\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}",
        "\x1b[23;5H",
    );
    assert_eq!(hermes_repl.status("hermes"), Some(Working));

    // Classic REPL clarify & skill-setup outer frame -> Blocked.
    hermes_repl.emit(
        "\x1b[2J\x1b[16;1H\u{256d}\u{2500} \u{1f511} Skill Setup Required \u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{256e}\
         \x1b[17;1H\u{2502} Enter secret below (hidden), ESC or Ctrl+C to skip \u{2502}\
         \x1b[18;1H\u{2570}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{256f}\
         \x1b[20;1H  secret hidden \u{00b7} Enter to skip  (118s)\
         \x1b[21;1H \u{2695} claude-sonnet-4-5 \u{00b7} 00m18s \u{00b7} \u{26a0} YOLO\
         \x1b[22;1H\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\
         \x1b[23;1H\u{1f511} \u{276f} ",
        "\x1b[23;6H",
    );
    assert_eq!(hermes_repl.status("hermes"), Some(Blocked));

    hermes_repl.emit(
        "\x1b[2J\x1b[21;1H \u{2695} claude-sonnet-4-5 \u{00b7} 00m22s \u{00b7} \u{26a0} YOLO\
         \x1b[22;1H\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\
         \x1b[23;1H\u{276f} ",
        "\x1b[23;3H",
    );
    assert_eq!(hermes_repl.status("hermes"), Some(Idle));
}

#[test]
fn cli_workbench_activity_gemini_grokbuild_hermes_ignores_body_quotes_and_isolates_apps() {
    use ProgramStatus::{Blocked, Idle, Working};

    // 1. Body anti-false-positive: assistant replies quoting cancel/confirm/modal phrases above
    //    each CLI's idle composer must remain Idle (never false Working or Blocked).
    let mut gemini_quote = LivePty::spawn(WIDE_SIZE);
    gemini_quote.emit(
        "\x1b]0;Gemini CLI (shiju)                                                              \x07\
         \x1b[2J\x1b[15;1H\u{2726} During streaming Gemini shows Thinking... (esc to cancel, 5s).\
         \x1b[16;1H  Confirmation dialogs render:\
         \x1b[17;1H  \u{25cf} 1. Allow once\
         \x1b[18;1H  \u{25cb} 2. No, suggest changes (esc)\
         \x1b[19;1H  or Enter to submit \u{00b7} Esc to cancel.\
         \x1b[21;1H\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\
         \x1b[22;1H *   Type your message or @path/to/file\
         \x1b[24;1H ~/shiju                                      gemini-2.5-pro (93% context left)",
        "\x1b[22;5H",
    );
    assert_eq!(gemini_quote.status("gemini"), Some(Idle));
    assert_eq!(gemini_quote.status("grokbuild"), None);
    assert_eq!(gemini_quote.status("hermes"), None);

    let mut grok_quote = LivePty::spawn(WIDE_SIZE);
    grok_quote.emit(
        "\x1b[?1049h\x1b[2J\
         \x1b[15;1HThe status bar shows Responding\u{2026} \u{2502} Grok 4.6 \u{2502} 14% ctx [stop]\
         \x1b[16;1Hand \"Press Ctrl+c to cancel the turn\" when Esc is pressed.\
         \x1b[17;1HApproval rows list \u{276f} Allow once, Always allow, and Other (type your own answer).\
         \x1b[18;1H\u{2191}/\u{2193} navigate \u{00b7} \u{2190}/\u{2192} question \u{00b7} enter confirm \u{00b7} esc cancel\
         \x1b[22;1H shiju \u{2502} Grok 4.6 \u{2502} 19% ctx \u{2502} agent idle\
         \x1b[23;1H > Type a message...",
        "\x1b[23;21H",
    );
    assert_eq!(grok_quote.status("grokbuild"), Some(Idle));
    assert_eq!(grok_quote.status("grok"), None);
    assert_eq!(grok_quote.status("gemini"), None);
    assert_eq!(grok_quote.status("hermes"), None);

    let mut hermes_quote = LivePty::spawn(WIDE_SIZE);
    hermes_quote.emit(
        "\x1b]0;Hermes\x07\x1b[?1049h\x1b[2J\
         \x1b[15;1HPrompts include \u{26a0} approval required \u{00b7} command, Other (type your answer),\
         \x1b[16;1H\u{2191}/\u{2193} select \u{00b7} Enter confirm \u{00b7} Esc/Ctrl+C deny, \u{1f510} sudo password required,\
         \x1b[17;1Hand placeholder Ctrl+C to interrupt\u{2026} while busy.\
         \x1b[22;1H \u{2500} ready \u{2502} claude-sonnet-4-5 \u{2502} [\u{2588}\u{2588}\u{2591}\u{2591}\u{2591}\u{2591}\u{2591}\u{2591}\u{2591}\u{2591}] 20%\
         \x1b[23;1H \u{276f}  ",
        "\x1b[23;5H",
    );
    assert_eq!(hermes_quote.status("hermes"), Some(Idle));
    assert_eq!(hermes_quote.status("gemini"), None);
    assert_eq!(hermes_quote.status("grokbuild"), None);

    // 2. OSC 7501 protocol isolation, wrong-key rejection (`"grok"` vs `"grokbuild"`), and
    //    zero vt100::Parser allocation on OSC-only / title-only streams.
    let mut tracker = ActivityTracker::default();
    let replay = std::collections::VecDeque::from(
        b"\x1b]0;my-workspace\x07\
          \x1b]7501;state=working:app=grok\x07\
          \x1b]7501;state=working:id=child_1:app=gemini\x07\
          \x1b]7501;state=blocked:app=hermes\x07"
            .to_vec(),
    );
    let len = replay.len() as u64;
    tracker.observe(replay.as_slices().0, WIDE_SIZE);
    let now = Instant::now();

    assert_eq!(tracker.status_at("grok", WIDE_SIZE, &replay, len, now), None);
    assert_eq!(tracker.status_at("grokbuild", WIDE_SIZE, &replay, len, now), None);
    assert_eq!(tracker.status_at("gemini", WIDE_SIZE, &replay, len, now), None);
    assert_eq!(tracker.status_at("hermes", WIDE_SIZE, &replay, len, now), Some(Blocked));
    assert_eq!(tracker.status_at("shell", WIDE_SIZE, &replay, len, now), None);
    assert!(!tracker.has_screen_parser(), "OSC-only checks must not allocate vt100::Parser");

    // Explicit OSC 7501 for grokbuild & gemini works and does not allocate vt100::Parser.
    let more = b"\x1b]7501;state=working:app=grokbuild\x07\x1b]7501;state=idle:app=gemini\x07";
    let mut replay2 = replay;
    replay2.extend(more.iter().copied());
    tracker.observe(more, WIDE_SIZE);
    let len2 = replay2.len() as u64;
    assert_eq!(tracker.status_at("grokbuild", WIDE_SIZE, &replay2, len2, now), Some(Working));
    assert_eq!(tracker.status_at("grok", WIDE_SIZE, &replay2, len2, now), None);
    assert_eq!(tracker.status_at("gemini", WIDE_SIZE, &replay2, len2, now), Some(Idle));
    assert!(!tracker.has_screen_parser());
}
