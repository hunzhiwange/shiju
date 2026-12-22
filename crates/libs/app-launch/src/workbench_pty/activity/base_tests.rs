use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use crate::{
    host,
    request::LaunchMaterial,
    workbench_pty::{ProgramStatus, PtySize, REPLAY_CAPACITY, WorkbenchPty},
};

use super::{ActivityTracker, Osc7501State, OscProgress};

const DEFAULT_SIZE: PtySize = PtySize { rows: 24, cols: 80 };

pub(super) struct Harness {
    pub(super) tracker: ActivityTracker,
    size: PtySize,
    replay: VecDeque<u8>,
    next: u64,
}

impl Harness {
    pub(super) fn new(size: PtySize) -> Self {
        Self {
            tracker: ActivityTracker::default(),
            size,
            replay: VecDeque::new(),
            next: 0,
        }
    }

    pub(super) fn feed(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8192) {
            self.tracker.append_output(chunk, self.size, &mut self.replay);
            self.next += chunk.len() as u64;
        }
    }

    pub(super) fn feed_split(&mut self, bytes: &[u8], chunk_size: usize) {
        for chunk in bytes.chunks(chunk_size.max(1)) {
            self.feed(chunk);
        }
    }

    pub(super) fn resize(&mut self, size: PtySize) {
        self.size = size;
        self.tracker.resize(size);
    }

    pub(super) fn status_at(&mut self, app_id: &str, now: Instant) -> Option<ProgramStatus> {
        self.tracker.status_at(app_id, self.size, &self.replay, self.next, now)
    }
}

#[test]
fn cli_workbench_activity_base_is_bounded_and_debounce_safe() {
    use ProgramStatus::{Blocked, Idle, Working};

    let t0 = Instant::now();

    // 1. Split OSC 0/2, OSC 7501 (with subagent id= filtering and per-app isolation),
    //    OSC 9;4 (0/1/2/3/4), and oversized unclosed OSC discard protection.
    let mut h = Harness::new(DEFAULT_SIZE);
    h.feed_split("\x1b]2;⠋ Running Codex\x07".as_bytes(), 2);
    assert_eq!(h.tracker.title().as_deref(), Some("⠋ Running Codex"));
    assert_eq!(h.status_at("codex", t0), Some(Working));
    assert_eq!(h.status_at("claude", t0), Some(Working));
    assert_eq!(h.status_at("shell", t0), None);
    assert!(!h.tracker.has_screen_parser(), "title/unknown checks must not allocate vt100::Parser");

    // Ordinary directory title returns None for codex and claude after debounce window.
    let t_dir = t0 + Duration::from_secs(1);
    h.feed_split(b"\x1b]0;my-project-dir\x1b\\", 3);
    assert_eq!(h.tracker.title().as_deref(), Some("my-project-dir"));
    assert_eq!(h.status_at("codex", t_dir), None);
    assert_eq!(h.status_at("claude", t_dir), None);

    // Oversized OSC 0/2 (>1024B), OSC 7501 (>4096B), and OSC 9;4 (>64B), including unclosed forms,
    // are safely discarded up to terminator without mutating existing state or eating next OSC.
    let mut oversized_title = b"\x1b]2;".to_vec();
    oversized_title.extend(std::iter::repeat_n(b'T', 1025));
    oversized_title.push(0x07);
    h.feed_split(&oversized_title, 17);
    assert_eq!(h.tracker.title().as_deref(), Some("my-project-dir"));

    let mut oversized_osc7501 = b"\x1b]7501;state=working:app=antigravity:pad=".to_vec();
    oversized_osc7501.extend(std::iter::repeat_n(b'P', 4100));
    oversized_osc7501.extend_from_slice(b"\x1b\\");
    h.feed_split(&oversized_osc7501, 61);
    assert_eq!(h.status_at("agy", t_dir), None);

    // OSC 9;4 split parsing & oversized unclosed discard before next valid OSC.
    h.feed_split(b"\x1b]9;Desktop notification ignored\x07", 3);
    assert_eq!(h.tracker.osc.osc9_4(), None);
    h.feed_split(b"\x1b]9;4;1;35\x07", 1);
    assert_eq!(h.tracker.osc.osc9_4(), Some(OscProgress::InProgress));
    h.feed_split(b"\x1b]9;4;3\x1b\\", 2);
    assert_eq!(h.tracker.osc.osc9_4(), Some(OscProgress::InProgress));
    h.feed_split(b"\x1b]9;4;4;80\x07", 2);
    assert_eq!(h.tracker.osc.osc9_4(), Some(OscProgress::Paused));
    h.feed_split(b"\x1b]9;4;2;80\x07", 2);
    assert_eq!(h.tracker.osc.osc9_4(), Some(OscProgress::Error));

    let mut unclosed_osc9_4 = b"\x1b]9;4;1;".to_vec();
    unclosed_osc9_4.extend(std::iter::repeat_n(b'9', 70));
    // Unclosed oversized OSC 9;4 interrupted directly by valid OSC 9;4;0 clear and OSC 7501:
    unclosed_osc9_4.extend_from_slice(b"\x1b]9;4;0\x07");
    unclosed_osc9_4.extend_from_slice(
        b"\x1b]7501;state=working:id=child_1:app=antigravity\x07\
          \x1b]7501;state=blocked:app=antigravity\x07\
          \x1b]7501;state=working:app=opencode\x07",
    );
    h.feed_split(&unclosed_osc9_4, 5);
    assert_eq!(h.tracker.osc.osc9_4(), None);
    assert_eq!(h.tracker.osc.osc7501_raw("antigravity"), Some(Osc7501State::Reported(Blocked)));
    assert_eq!(h.status_at("agy", t_dir), Some(Blocked));
    assert_eq!(h.status_at("opencode", t_dir), Some(Working));
    assert!(!h.tracker.has_screen_parser(), "protocol-reported opencode/agy must not build screen");

    // Remaining 9 standard CLI stubs return None without allocating vt100::Parser.
    for stub_id in [
        "gemini",
        "grokbuild",
        "hermes",
        "pi",
        "kimi",
        "omp",
        "openclaw",
        "mcode",
        "dsh",
    ] {
        assert_eq!(h.status_at(stub_id, t_dir), None, "stub {stub_id}");
    }
    for unknown_id in ["shell", "ssh", "claude-desktop", "grok", "mimo", ""] {
        assert_eq!(h.status_at(unknown_id, t_dir), None, "unknown {unknown_id}");
    }
    assert!(!h.tracker.has_screen_parser());

    // 2. Out-of-bounds dimensions never allocate vt100::Parser.
    for bad_size in [
        PtySize { rows: 0, cols: 80 },
        PtySize { rows: 257, cols: 80 },
        PtySize { rows: 24, cols: 1 },
        PtySize { rows: 24, cols: 513 },
    ] {
        let mut bad = Harness::new(bad_size);
        bad.feed(b"\x1b[?1049h\x1b[2J\x1b[24;1Hesc to interrupt");
        assert_eq!(bad.status_at("opencode", t0), None);
        assert!(!bad.tracker.has_screen_parser());
    }

    // 3. Truncated replay guard: when next > replay.len(), residual Working text in truncated
    //    ring buffer must NOT report Working until alt-screen switch or full-screen clear arrives.
    let mut truncated = Harness::new(DEFAULT_SIZE);
    let mut filler = vec![b'x'; REPLAY_CAPACITY + 512];
    filler.extend_from_slice(b"\r\nesc to interrupt");
    truncated.feed(&filler);
    assert!(truncated.next > truncated.replay.len() as u64);
    assert_eq!(truncated.status_at("shell", t0), None);
    assert!(!truncated.tracker.has_screen_parser());
    assert_eq!(
        truncated.status_at("opencode", t0),
        None,
        "truncated replay without boundary must not infer false Working"
    );
    // Partial text without clear still stays None.
    truncated.feed(b"\r\nstill truncated fragment esc to interrupt");
    assert_eq!(truncated.status_at("opencode", t0), None);
    // Split alternate-screen / full-screen clear boundary unlocks live screen inference.
    truncated.feed_split(b"\x1b[?1049h\x1b[2J\x1b[24;1Hesc to interrupt", 3);
    assert_eq!(truncated.status_at("opencode", t0), Some(Working));
    assert!(truncated.tracker.has_screen_parser());
    {
        let snap = super::Snapshot {
            app_id: "opencode",
            osc: &truncated.tracker.osc,
            screen: truncated.tracker.screen.handle(
                truncated.size,
                &truncated.replay,
                truncated.next,
            ),
        };
        assert!(snap.alternate_screen());
        assert_eq!(snap.osc9_4(), None);
        assert_eq!(snap.osc7501_for("opencode"), None);
        let rows = snap.bottom_rows(2).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1], "esc to interrupt");
    }

    // Resizing an active parser out of bounds drops the parser and returns None.
    let t_after_resize = t0 + Duration::from_secs(2);
    truncated.resize(PtySize { rows: 24, cols: 600 });
    assert!(!truncated.tracker.has_screen_parser());
    assert_eq!(truncated.status_at("opencode", t_after_resize), None);

    // 4. 700ms monotonic anti-flicker debounce on weak Working signals (screen & title):
    //    holds across transient clear-screen redraws up to <700ms, expires at >=700ms,
    //    and immediately settles on explicit Idle, Blocked, or OSC clear/terminal state.
    let mut debounce = Harness::new(DEFAULT_SIZE);
    let base = t0 + Duration::from_secs(10);

    // 4a. Screen weak Working -> transient non-alt blank redraw -> expires at 700ms.
    debounce.feed(b"\x1b[2J\x1b[24;1Hesc to interrupt");
    assert_eq!(debounce.status_at("opencode", base), Some(Working));
    debounce.feed(b"\x1b[2J"); // mid-redraw blank screen (off alternate screen -> raw None)
    assert_eq!(debounce.status_at("opencode", base + Duration::from_millis(120)), Some(Working));
    assert_eq!(debounce.status_at("opencode", base + Duration::from_millis(699)), Some(Working));
    // Must never leak to another app_id while holding Working for opencode:
    assert_eq!(debounce.status_at("claude", base + Duration::from_millis(120)), None);
    assert_eq!(debounce.status_at("shell", base + Duration::from_millis(120)), None);
    assert_eq!(debounce.status_at("opencode", base + Duration::from_millis(700)), None);

    // 4b. Title weak Working -> blank/project title -> immediate convergence on explicit Idle.
    let t1 = base + Duration::from_secs(2);
    debounce.feed(b"\x1b]2;\xe2\xa0\x8b Claude thinking\x07");
    assert_eq!(debounce.status_at("claude", t1), Some(Working));
    debounce.feed(b"\x1b]2;workspace\x07");
    assert_eq!(debounce.status_at("claude", t1 + Duration::from_millis(100)), Some(Working));
    debounce.feed(b"\x1b]2;\xe2\x9c\xb3 Ready\x07");
    assert_eq!(debounce.status_at("claude", t1 + Duration::from_millis(150)), Some(Idle));

    // 4c. Title weak Working -> blank/project title -> immediate convergence on explicit Blocked.
    let t2 = t1 + Duration::from_secs(2);
    debounce.feed(b"\x1b]2;\xe2\xa0\x8b Codex running\x07");
    assert_eq!(debounce.status_at("codex", t2), Some(Working));
    debounce.feed(b"\x1b]2;workspace\x07");
    assert_eq!(debounce.status_at("codex", t2 + Duration::from_millis(80)), Some(Working));
    debounce.feed(b"\x1b]2;Codex - Action Required\x07");
    assert_eq!(debounce.status_at("codex", t2 + Duration::from_millis(120)), Some(Blocked));

    // 4d. Screen weak Working -> blank redraw -> immediate convergence on OSC 9;4;0 clear
    //     and on OSC 7501 state=clear without waiting 700ms.
    let t3 = t2 + Duration::from_secs(2);
    debounce.feed(b"\x1b[2J\x1b[24;1Hesc to interrupt");
    assert_eq!(debounce.status_at("opencode", t3), Some(Working));
    debounce.feed(b"\x1b]2;Responding - grok\x07");
    assert_eq!(debounce.status_at("grokbuild", t3), Some(Working));
    debounce.feed(b"\x1b[2J\x1b]2;workspace\x07\x1b]9;4;0\x07");
    assert_eq!(debounce.status_at("grokbuild", t3 + Duration::from_millis(50)), None);
    // Progress clears apply only to products that consume progress.
    assert_eq!(debounce.status_at("opencode", t3 + Duration::from_millis(50)), Some(Working));

    let t4 = t3 + Duration::from_secs(2);
    debounce.feed(b"\x1b[2J\x1b[24;1Hesc to interrupt");
    assert_eq!(debounce.status_at("opencode", t4), Some(Working));
    debounce.feed(b"\x1b[2J\x1b]7501;state=clear:app=opencode\x07");
    assert_eq!(debounce.status_at("opencode", t4 + Duration::from_millis(50)), None);

    // 5. End-to-end WorkbenchPty::program_status integration check.
    let root = tempfile::tempdir().unwrap();
    let cwd = root.path().canonicalize().unwrap();
    let cmd = host::command(
        LaunchMaterial {
            program: "/bin/sh".into(),
            cwd: cwd.clone(),
            args: vec![
                "-c".into(),
                "printf '\\033]2;\\342\\234\\263 Claude\\007\\033]7501;state=working:app=antigravity\\007ready'".into(),
            ],
            skip_permissions: false,
        },
        &cwd,
        &[],
    )
    .unwrap();
    let pty = WorkbenchPty::spawn(cmd, root.path(), DEFAULT_SIZE).unwrap();
    let mut attachment = pty.attach(0).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut buf = Vec::new();
    while !buf.ends_with(b"ready") {
        let rem = deadline.saturating_duration_since(Instant::now());
        assert!(!rem.is_zero(), "timed out waiting for ready");
        let out = pty.read(&mut attachment, rem).unwrap();
        buf.extend(out.bytes);
    }
    assert_eq!(pty.program_status("claude"), Some(Idle));
    assert_eq!(pty.program_status("codex"), Some(Idle));
    assert_eq!(pty.program_status("agy"), Some(Working));
    assert_eq!(pty.antigravity_status(), Some(Working));
    assert_eq!(pty.program_status("shell"), None);
}

#[test]
fn cli_workbench_activity_registry_covers_all_forty_two_interactive_apps_without_eviction() {
    use super::KnownApp;
    use vw_api_app_identity::AppId;

    let apps = [
        ("opencode", AppId::OpenCode, KnownApp::OpenCode),
        ("agy", AppId::Agy, KnownApp::Agy),
        ("claude", AppId::Claude, KnownApp::Claude),
        ("codex", AppId::Codex, KnownApp::Codex),
        ("gemini", AppId::Gemini, KnownApp::Gemini),
        ("grokbuild", AppId::GrokBuild, KnownApp::GrokBuild),
        ("hermes", AppId::Hermes, KnownApp::Hermes),
        ("pi", AppId::Pi, KnownApp::Pi),
        ("kimi", AppId::Kimi, KnownApp::Kimi),
        ("omp", AppId::Omp, KnownApp::Omp),
        ("openclaw", AppId::OpenClaw, KnownApp::OpenClaw),
        ("mcode", AppId::Mcode, KnownApp::Mcode),
        ("dsh", AppId::Dsh, KnownApp::Dsh),
        ("shiju", AppId::ShiJu, KnownApp::ShiJu),
        ("copilot", AppId::Copilot, KnownApp::Copilot),
        ("cursor", AppId::Cursor, KnownApp::Cursor),
        ("droid", AppId::Droid, KnownApp::Droid),
        ("auggie", AppId::Auggie, KnownApp::Auggie),
        ("autohand", AppId::Autohand, KnownApp::Autohand),
        ("mimo-code", AppId::MiMoCode, KnownApp::MiMoCode),
        ("qoder", AppId::Qoder, KnownApp::Qoder),
        ("trae", AppId::Trae, KnownApp::Trae),
        ("nova", AppId::Nova, KnownApp::Nova),
        ("dimcode", AppId::DimCode, KnownApp::DimCode),
        ("dirac", AppId::Dirac, KnownApp::Dirac),
        ("aionrs", AppId::Aionrs, KnownApp::Aionrs),
        ("amp", AppId::Amp, KnownApp::Amp),
        ("codebuddy", AppId::CodeBuddy, KnownApp::CodeBuddy),
        ("cortex-code", AppId::CortexCode, KnownApp::CortexCode),
        ("goose", AppId::Goose, KnownApp::Goose),
        ("harn", AppId::Harn, KnownApp::Harn),
        ("iflow", AppId::Iflow, KnownApp::Iflow),
        ("junie", AppId::Junie, KnownApp::Junie),
        ("kilocode", AppId::KiloCode, KnownApp::KiloCode),
        ("kiro", AppId::Kiro, KnownApp::Kiro),
        ("poolside", AppId::Poolside, KnownApp::Poolside),
        ("qwen", AppId::Qwen, KnownApp::Qwen),
        ("sigit", AppId::Sigit, KnownApp::Sigit),
        ("snow", AppId::Snow, KnownApp::Snow),
        ("stakpak", AppId::Stakpak, KnownApp::Stakpak),
        ("vibe", AppId::Vibe, KnownApp::Vibe),
        ("vtcode", AppId::VtCode, KnownApp::VtCode),
    ];
    assert_eq!(apps.len(), 42);
    assert_eq!(KnownApp::COUNT, apps.len());
    let mut h = Harness::new(DEFAULT_SIZE);
    let now = Instant::now();
    for (index, (id, identity, known)) in apps.into_iter().enumerate() {
        assert_eq!(serde_json::to_value(identity).unwrap(), id);
        assert_eq!(KnownApp::from_id(id), Some(known));
        assert_eq!(known as usize, index);
        let state = if index % 2 == 0 { "working" } else { "idle" };
        h.feed_split(format!("\x1b]7501;state={state}:app={id}\x1b\\").as_bytes(), 3);
    }
    for (index, (id, _, _)) in apps.into_iter().enumerate() {
        let expected = if index % 2 == 0 { ProgramStatus::Working } else { ProgramStatus::Idle };
        assert_eq!(
            h.tracker.osc.osc7501_for_app_id(id),
            Some(Osc7501State::Reported(expected)),
            "{id}"
        );
        // Exercise every cache and debounce slot independently of detector support.
        let _ = h.status_at(id, now);
        assert!(!h.tracker.has_screen_parser(), "{id}");
    }

    for (id, alias) in [
        ("agy", "antigravity"),
        ("kimi", "kimi-code"),
        ("mimo-code", "mimo"),
        ("cursor", "cursor-agent"),
        ("dimcode", "dim"),
        ("trae", "traecli"),
        ("kiro", "kiro-cli"),
        ("kilocode", "kilo"),
        ("poolside", "pool"),
    ] {
        let mut alias_only = Harness::new(DEFAULT_SIZE);
        alias_only.feed(format!("\x1b]7501;state=working:app={alias}\x07").as_bytes());
        assert!(alias_only.tracker.osc.has_strong_working(id));
        alias_only.feed(format!("\x1b]7501;state=clear:app={alias}\x07").as_bytes());
        assert_eq!(alias_only.tracker.osc.osc7501_for_app_id(id), Some(Osc7501State::Cleared));
        assert!(alias_only.tracker.osc.settle_epoch_for(id) > 0);
        assert_eq!(alias_only.tracker.osc.settle_epoch_for("shiju"), 0);
    }

    h.feed(b"visible output");
    for id in [
        "corust-agent", "deepagents", "glm-agent", "claude-desktop", "shell", "grok",
        "antigravity", "cursor-agent", "Shiju",
    ] {
        assert_eq!(KnownApp::from_id(id), None);
        assert_eq!(h.status_at(id, now), None);
        assert!(!h.tracker.has_screen_parser(), "{id}");
    }
}

#[test]
fn cli_workbench_activity_extended_progress_is_scoped_and_clears_on_live_screens() {
    use ProgramStatus::{Blocked, Working};

    let now = Instant::now();
    for (app, payload, expected) in [
        ("copilot", "3;0", Some(Working)),
        ("copilot", "3;", None),
        ("droid", "3;", Some(Working)),
        ("droid", "3;0", None),
        ("dimcode", "3", Some(Working)),
        ("dimcode", "4;100", Some(Blocked)),
        ("dimcode", "4;80", None),
        ("dimcode", "1;-1", None),
        ("cursor", "3;0", None),
    ] {
        let mut h = Harness::new(DEFAULT_SIZE);
        h.feed(b"project");
        assert_eq!(h.status_at(app, now), None);
        h.feed_split(format!("\x1b]9;4;{payload}\x07").as_bytes(), 1);
        assert_eq!(h.status_at(app, now), expected, "{app} {payload}");
        h.feed_split(b"\x1b]9;4;0\x1b\\", 1);
        assert_eq!(h.status_at(app, now), None, "{app} clear");
    }
}
