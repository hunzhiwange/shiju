use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use crate::{
    host,
    request::LaunchMaterial,
    workbench_pty::{ProgramStatus, PtyAttachment, PtySize, REPLAY_CAPACITY, WorkbenchPty},
};

use super::super::ActivityTracker;

const DEFAULT_SIZE: PtySize = PtySize { rows: 24, cols: 80 };
const NARROW_SIZE: PtySize = PtySize { rows: 20, cols: 36 };

struct LivePtyHarness {
    _root: tempfile::TempDir,
    pty: WorkbenchPty,
    attachment: PtyAttachment,
}

impl LivePtyHarness {
    fn spawn(size: PtySize) -> Self {
        let root = tempfile::tempdir().unwrap();
        let cwd = root.path().canonicalize().unwrap();
        let cmd = host::command(
            LaunchMaterial {
                program: "/bin/sh".into(),
                cwd: cwd.clone(),
                args: vec![
                    "-c".into(),
                    "stty raw -echo && printf '\\033[2JREADY' && exec cat".into(),
                ],
                skip_permissions: false,
            },
            &cwd,
            &[],
        )
        .unwrap();
        let pty = WorkbenchPty::spawn(cmd, &cwd, size).unwrap();
        let mut attachment = pty.attach(0).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut boot = Vec::new();
        while !boot.ends_with(b"\x1b[2JREADY") {
            let rem = deadline.saturating_duration_since(Instant::now());
            assert!(!rem.is_zero(), "timed out waiting for raw cat PTY bootstrap");
            let out = pty.read(&mut attachment, rem).unwrap();
            boot.extend(out.bytes);
        }
        Self { _root: root, pty, attachment }
    }

    fn send(&mut self, frame: &str) {
        let bytes = frame.as_bytes();
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut echoed = 0usize;
        for chunk in bytes.chunks(256) {
            let mut written = 0usize;
            while written < chunk.len() {
                written += self.pty.write(&self.attachment, &chunk[written..]).unwrap();
            }
            while echoed < chunk.len() {
                let rem = deadline.saturating_duration_since(Instant::now());
                assert!(!rem.is_zero(), "timed out waiting for PTY frame echo");
                let out = self.pty.read(&mut self.attachment, rem).unwrap();
                echoed += out.bytes.len();
            }
            echoed -= chunk.len();
        }
    }

    fn resize(&mut self, size: PtySize) {
        self.pty.resize(&self.attachment, size).unwrap();
    }

    fn status(&self, app_id: &str) -> Option<ProgramStatus> {
        self.pty.program_status(app_id)
    }
}

struct TrackerHarness {
    tracker: ActivityTracker,
    size: PtySize,
    replay: VecDeque<u8>,
    next: u64,
}

impl TrackerHarness {
    fn new(size: PtySize) -> Self {
        Self { tracker: ActivityTracker::default(), size, replay: VecDeque::new(), next: 0 }
    }

    fn feed_split(&mut self, bytes: &[u8], chunk_size: usize) {
        for chunk in bytes.chunks(chunk_size.max(1)) {
            self.tracker.observe(chunk, self.size);
            let discard = (self.replay.len() + chunk.len()).saturating_sub(REPLAY_CAPACITY);
            self.replay.drain(..discard);
            self.replay.extend(chunk);
            self.next += chunk.len() as u64;
        }
    }

    fn resize(&mut self, size: PtySize) {
        self.size = size;
        self.tracker.resize(size);
    }

    fn status_at(&mut self, app_id: &str, now: Instant) -> Option<ProgramStatus> {
        self.tracker.status_at(app_id, self.size, &self.replay, self.next, now)
    }
}

#[test]
fn cli_workbench_activity_mcode_and_dsh_live_turns() {
    use ProgramStatus::{Blocked, Idle, Working};

    // Real WorkbenchPty replay: neither `mcode` (@minimax-ai/code) nor `dsh` (@deepseek-ai/dsh)
    // is installed or has verified local CLI/TUI specimens on this host, so both must remain
    // explicitly `None` across Xiaomi MiMoCode (`mimo` / `@mimo-ai/cli`) frames, model-name
    // outputs, multi-line prompts, history views, and foreign app status protocols.
    let mut live = LivePtyHarness::spawn(DEFAULT_SIZE);

    // 1. Xiaomi MiMoCode (`@mimo-ai/cli` v0.1.17, binary `mimo`, ACP key `mimo-code`) frames:
    //    must never trigger `mcode` (MiniMax Code) or `dsh`.
    live.send(
        "\x1b]2;\u{280b} MiMo Code: Where Models and Agents Co-Evolve\x07\
         \x1b]7501;state=working:app=mimo\x07\
         \x1b]7501;state=working:app=mimo-code\x07\
         \x1b]9;4;1;45\x07\
         \x1b[?1049h\x1b[2J\x1b[1;1HMiMoCode v0.1.17 (MiMo Auto)\r\n\
         \x1b[20;1H\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\r\n\
         \x1b[21;1H\u{276f} Running tool check...\r\n\
         \x1b[23;1H  esc to interrupt \u{00b7} ctrl+c to interrupt",
    );
    assert_eq!(live.status("mcode"), None);
    assert_eq!(live.status("dsh"), None);
    assert_eq!(live.status("mimo-code"), Some(Working));
    assert_eq!(live.status("mimo"), None);
    assert_eq!(live.status("shell"), None);

    // MiMo permission/approval lookalike frame must not report Blocked for `mcode` or `dsh`.
    live.send(
        "\x1b]2;MiMo Code - Action Required\x07\
         \x1b]7501;state=blocked:app=mimo-code\x07\
         \x1b[2J\x1b[16;1H\u{25b3} permission required\r\n\
         \x1b[17;1HDo you want to proceed with `mimo` shell execution?\r\n\
         \x1b[19;1H\u{276f} 1. Yes\r\n\
         \x1b[20;1H  2. No\r\n\
         \x1b[23;1H\u{21c6} select \u{00b7} enter confirm \u{00b7} esc dismiss",
    );
    assert_eq!(live.status("mcode"), None);
    assert_eq!(live.status("dsh"), None);
    assert_eq!(live.status("mimo-code"), Some(Blocked));
    assert_eq!(live.status("shell"), None);
    // Meanwhile, the exact same OpenCode-shaped permission frame DOES match `opencode`,
    // proving the real PTY captured and parsed the frame while isolating `mcode` and `dsh`.
    assert_eq!(live.status("opencode"), Some(Blocked));

    // 2. Ordinary command stdout mentioning MiniMax / MiniMax Code / mcode and DeepSeek /
    //    DeepSeek Harness / dsh alongside generic busy/prompt keywords.
    live.send(
        "\x1b[?1049l\x1b]9;4;0\x07\x1b]0;shiju-workspace\x07\x1b[2J\
         \x1b[1;1H$ env MINIMAX_DATA_DIR=/tmp/minimax mcode --session demo_01\r\n\
         \x1b[2;1HModel: MiniMax-M2 / MiniMax-Text-01 (MiniMax Code CLI)\r\n\
         \x1b[3;1H$ DSH_HOME=/tmp/dsh dsh --profile headless --dump-config\r\n\
         \x1b[4;1HModel: DeepSeek-R1 / DeepSeek-V3.2 (DeepSeek Harness)\r\n\
         \x1b[5;1HStatus prose: Working... Thinking... Action Required · esc to interrupt",
    );
    assert_eq!(live.status("mcode"), None);
    assert_eq!(live.status("dsh"), None);
    assert_eq!(live.status("shell"), None);

    // 3. Multi-line user input editor and scrollback history / transcript review frames,
    //    including narrow terminal resize.
    live.resize(NARROW_SIZE);
    live.send(
        "\x1b[2J\x1b[1;1H--- Transcript History (q to quit) ---\r\n\
         \x1b[3;1H[turn 1] MiniMax Code working...\r\n\
         \x1b[4;1H[turn 1] DeepSeek Harness waiting...\r\n\
         \x1b[14;1H\u{256d}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{256e}\r\n\
         \x1b[15;1H\u{2502} > compare MiniMax and DeepSeek   \u{2502}\r\n\
         \x1b[16;1H\u{2502}   ... multi-line line 2          \u{2502}\r\n\
         \x1b[17;1H\u{2502}   ... esc to interrupt literal   \u{2502}\r\n\
         \x1b[18;1H\u{2570}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{2500}\u{256f}\r\n\
         \x1b[19;1H  Shift+Enter newline · Enter send",
    );
    assert_eq!(live.status("mcode"), None);
    assert_eq!(live.status("dsh"), None);
    assert_eq!(live.status("shell"), None);

    // 4. Cross-app isolation against verified OSC 7501 & OSC 2 signals from other standard apps:
    //    `agy`, `opencode`, `claude`, and `codex` update accurately while `mcode`, `dsh`, and
    //    `shell` remain strictly `None`.
    live.send(
        "\x1b]7501;state=working:app=antigravity\x07\
         \x1b]7501;state=idle:app=opencode\x07\
         \x1b]2;\u{2733} Ready\x07",
    );
    assert_eq!(live.status("agy"), Some(Working));
    assert_eq!(live.status("opencode"), Some(Idle));
    assert_eq!(live.status("claude"), Some(Idle));
    assert_eq!(live.status("codex"), Some(Idle));
    assert_eq!(live.status("mcode"), None);
    assert_eq!(live.status("dsh"), None);
    assert_eq!(live.status("shell"), None);
}

#[test]
fn cli_workbench_activity_mcode_and_dsh_no_pseudo_protocol_or_lazy_screen_allocation() {
    use ProgramStatus::{Blocked, Working};

    let t0 = Instant::now();
    let mut h = TrackerHarness::new(DEFAULT_SIZE);

    // Split stream containing unverified `app=mcode` / `app=dsh` OSC 7501 tags, `app=mimo-code`,
    // generic OSC 9;4 progress, spinner OSC 2 title, and screen footer payloads:
    // querying `mcode`, `dsh`, `shell`, or `ssh` must NEVER fabricate status from
    // unverified protocol tags AND must NEVER allocate a `vt100::Parser`.
    h.feed_split(
        "\x1b]2;\u{280b} MiniMax Code & DeepSeek Harness\x07\
         \x1b]9;4;1;75\x07\
         \x1b]7501;state=working:app=mcode\x07\
         \x1b]7501;state=blocked:app=dsh\x07\
         \x1b]7501;state=working:app=mimo-code\x07\
         \x1b]7501;state=blocked:app=antigravity\x07\
         \x1b[?1049h\x1b[2J\x1b[24;1HMiniMax DeepSeek esc to interrupt"
            .as_bytes(),
        5,
    );

    assert_eq!(h.status_at("mimo-code", t0), Some(Working));
    for isolated_id in ["mcode", "dsh", "mimo", "shell", "ssh", ""] {
        assert_eq!(h.status_at(isolated_id, t0), None, "expected None for {isolated_id}");
    }
    assert_eq!(h.status_at("agy", t0), Some(Blocked));
    assert!(!h.tracker.has_screen_parser(), "mcode/dsh/agy checks must not allocate vt100::Parser");

    // Even after another app arms a weak-Working 700ms debounce hold and resizes to narrow cols,
    // `mcode` and `dsh` never inherit foreign WorkingHold state.
    let t1 = t0 + Duration::from_secs(1);
    h.feed_split("\x1b]9;4;0\x07\x1b]2;\u{280b} Running Codex\x07".as_bytes(), 4);
    assert_eq!(h.status_at("codex", t1), Some(Working));
    h.resize(NARROW_SIZE);
    h.feed_split(b"\x1b]2;project-dir\x07", 3);
    assert_eq!(h.status_at("codex", t1 + Duration::from_millis(120)), Some(Working));
    assert_eq!(h.status_at("mcode", t1 + Duration::from_millis(120)), None);
    assert_eq!(h.status_at("dsh", t1 + Duration::from_millis(120)), None);
    assert_eq!(h.status_at("shell", t1 + Duration::from_millis(120)), None);
}
