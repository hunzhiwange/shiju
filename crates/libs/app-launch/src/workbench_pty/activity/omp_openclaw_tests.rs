use std::{
    collections::VecDeque,
    process::Command,
    time::{Duration, Instant},
};

use crate::{
    host,
    request::LaunchMaterial,
    workbench_pty::{
        ProgramStatus, PtyAttachment, PtySize, REPLAY_CAPACITY, WorkbenchPty,
        activity::ActivityTracker,
    },
};

const DEFAULT_SIZE: PtySize = PtySize { rows: 24, cols: 80 };
const DEADLINE: Duration = Duration::from_secs(5);

fn interactive_cat(root: &tempfile::TempDir) -> Command {
    let cwd = root.path().canonicalize().unwrap();
    host::command(
        LaunchMaterial {
            program: "/bin/sh".into(),
            cwd: cwd.clone(),
            args: vec!["-c".into(), "stty raw -echo; exec cat".into()],
            skip_permissions: false,
        },
        &cwd,
        &[],
    )
    .unwrap()
}

fn emit_and_sync(
    pty: &WorkbenchPty,
    attachment: &mut PtyAttachment,
    seq: &mut u32,
    payload: &str,
) {
    *seq += 1;
    let sentinel = format!("\x1b]9;sync-{}\x07", *seq);
    let mut frame = String::with_capacity(payload.len() + sentinel.len());
    frame.push_str(payload);
    frame.push_str(&sentinel);
    for chunk in frame.as_bytes().chunks(1024) {
        let written = pty.write(attachment, chunk).unwrap();
        assert_eq!(written, chunk.len());
    }

    let deadline = Instant::now() + DEADLINE;
    let needle = sentinel.into_bytes();
    let mut seen = Vec::new();
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        assert!(!remaining.is_zero(), "timed out waiting for PTY frame sync {}", *seq);
        let out = pty.read(attachment, remaining).unwrap();
        seen.extend(out.bytes);
        if seen.windows(needle.len()).any(|w| w == needle.as_slice()) {
            break;
        }
    }
}

fn rule(cols: usize) -> String {
    "─".repeat(cols)
}

#[test]
fn cli_workbench_activity_omp_openclaw_live_turns() {
    use ProgramStatus::{Blocked, Idle, Working};

    let root = tempfile::tempdir().unwrap();

    // 1. Live WorkbenchPty replay for Oh My Pi (`omp` v18.22.0):
    //    OSC 7501 (`app=omp`, default `terminal.programStatus = true`) + `tui.titleState`
    //    across two turns, ask/approval dialog hold, interrupt -> idle, and teardown clear.
    let omp_pty = WorkbenchPty::spawn(interactive_cat(&root), root.path(), DEFAULT_SIZE).unwrap();
    let mut omp_att = omp_pty.attach(0).unwrap();
    let mut omp_seq = 0;

    // Cross-app OSC 7501 and subagent `id=` records must not affect `omp`.
    emit_and_sync(
        &omp_pty,
        &mut omp_att,
        &mut omp_seq,
        "\x1b]7501;state=working:app=opencode\x07\
         \x1b]7501;state=blocked:app=antigravity\x07\
         \x1b]7501;state=working:id=subagent_1:app=omp\x1b\\",
    );
    assert_eq!(omp_pty.program_status("omp"), None);

    // Startup ready report (`run-status.ts` + `title-generator.ts`).
    emit_and_sync(
        &omp_pty,
        &mut omp_att,
        &mut omp_seq,
        "\x1b]0;π > shiju\x07\x1b]7501;state=idle:app=omp\x1b\\",
    );
    assert_eq!(omp_pty.program_status("omp"), Some(Idle));
    assert_eq!(omp_pty.program_status("openclaw"), None);
    assert_eq!(omp_pty.program_status("shell"), None);

    // Turn 1: working -> blocked (question/permission dialog) -> working -> done (Idle).
    emit_and_sync(
        &omp_pty,
        &mut omp_att,
        &mut omp_seq,
        "\x1b]0;π ⠋ shiju\x07\x1b]7501;state=working:app=omp\x1b\\",
    );
    assert_eq!(omp_pty.program_status("omp"), Some(Working));

    emit_and_sync(
        &omp_pty,
        &mut omp_att,
        &mut omp_seq,
        "\x1b]0;π ! shiju\x07\
         \x1b]7501;state=blocked:kind=question:app=omp:msg=V2hpY2ggdGFyZ2V0Pw==\x1b\\",
    );
    assert_eq!(omp_pty.program_status("omp"), Some(Blocked));

    emit_and_sync(
        &omp_pty,
        &mut omp_att,
        &mut omp_seq,
        "\x1b]0;π ⠙ shiju\x07\x1b]7501;state=working:app=omp\x1b\\",
    );
    assert_eq!(omp_pty.program_status("omp"), Some(Working));

    emit_and_sync(
        &omp_pty,
        &mut omp_att,
        &mut omp_seq,
        "\x1b]0;π > shiju\x07\x1b]7501;state=done:app=omp\x1b\\",
    );
    assert_eq!(omp_pty.program_status("omp"), Some(Idle));

    // Turn 2: working -> user interrupt (`state=idle`) -> UI teardown (`state=clear`).
    emit_and_sync(
        &omp_pty,
        &mut omp_att,
        &mut omp_seq,
        "\x1b]0;π ⠹ shiju\x07\x1b]7501;state=working:app=omp\x1b\\",
    );
    assert_eq!(omp_pty.program_status("omp"), Some(Working));

    emit_and_sync(
        &omp_pty,
        &mut omp_att,
        &mut omp_seq,
        "\x1b]0;π > shiju\x07\x1b]7501;state=idle:app=omp\x1b\\",
    );
    assert_eq!(omp_pty.program_status("omp"), Some(Idle));

    emit_and_sync(
        &omp_pty,
        &mut omp_att,
        &mut omp_seq,
        "\x1b]7501;state=clear\x1b\\\x1b]0;\x07",
    );
    assert_eq!(omp_pty.program_status("omp"), None);
    drop(omp_att);
    let _ = omp_pty.stop();

    // 2. Live WorkbenchPty replay for OpenClaw (`openclaw` v2026.10.10 / v2026.11.1):
    //    Negative service/health/connecting frames stay `None`, interactive TUI turns
    //    transition Idle -> Working -> Blocked -> Working -> Idle across two turns,
    //    narrow resize, cancel, and disconnect.
    let oc_pty = WorkbenchPty::spawn(interactive_cat(&root), root.path(), DEFAULT_SIZE).unwrap();
    let mut oc_att = oc_pty.attach(0).unwrap();
    let mut oc_seq = 0;
    let border80 = rule(80);
    let footer80 =
        " agent main | session workbench-42 | claude-sonnet-4-6 | deliver:off | tokens 1.2k/200k (1%)";

    // Negative A: background gateway service / health probe / heartbeat / queue logs + OSC 9;4.
    emit_and_sync(
        &oc_pty,
        &mut oc_att,
        &mut oc_seq,
        "\x1b[2J\x1b[H\x1b]9;4;3;0\x1b\\\
         [openclaw] gateway starting on ws://127.0.0.1:18789\r\n\
         ◐ Probing gateway health…\r\n\
         Heartbeat: 5m (main)\r\n\
         Queued system events (2): session.sync | health.ok\r\n",
    );
    assert_eq!(oc_pty.program_status("openclaw"), None);

    // Negative B: TUI pre-ready `connecting | idle` and `⠋ starting up • 0s | subscribing...`.
    emit_and_sync(
        &oc_pty,
        &mut oc_att,
        &mut oc_seq,
        &format!(
            "\x1b[2J\x1b[H openclaw tui - ws://127.0.0.1:18789 - agent main - session workbench-42\r\n\
             \x20connecting | idle\r\n\
             {footer80}\r\n\
             {border80}\r\n\
             \x20\r\n\
             {border80}"
        ),
    );
    assert_eq!(oc_pty.program_status("openclaw"), None);

    emit_and_sync(
        &oc_pty,
        &mut oc_att,
        &mut oc_seq,
        &format!(
            "\x1b[2J\x1b[H openclaw tui - ws://127.0.0.1:18789 - agent main - session workbench-42\r\n\
             \r\n\
             \x20⠋ starting up • 0s | subscribing to session events\r\n\
             {footer80}\r\n\
             {border80}\r\n\
             \x20\r\n\
             {border80}"
        ),
    );
    assert_eq!(
        oc_pty.program_status("openclaw"),
        None,
        "gateway connection / session subscription startup spinner must never report Working"
    );

    // Connected & ready composer dock -> Idle.
    emit_and_sync(
        &oc_pty,
        &mut oc_att,
        &mut oc_seq,
        &format!(
            "\x1b[2J\x1b[H openclaw tui - ws://127.0.0.1:18789 - agent main - session workbench-42\r\n\
             \x20gateway connected | idle\r\n\
             {footer80}\r\n\
             {border80}\r\n\
             \x20\r\n\
             {border80}"
        ),
    );
    assert_eq!(oc_pty.program_status("openclaw"), Some(Idle));
    assert_eq!(oc_pty.program_status("omp"), None);

    // Turn 1: sending -> waiting phrase -> plugin approval (Blocked) -> streaming ->
    //         question prompt (Blocked, including collapsed pending bar) -> finishing -> Idle.
    emit_and_sync(
        &oc_pty,
        &mut oc_att,
        &mut oc_seq,
        &format!(
            "\x1b[2J\x1b[H openclaw tui - ws://127.0.0.1:18789 - agent main - session workbench-42\r\n\
             \x20user: inspect deployment\r\n\
             \r\n\
             \x20⠋ sending • 0s | gateway connected\r\n\
             {footer80}\r\n\
             {border80}\r\n\
             \x20\r\n\
             {border80}"
        ),
    );
    assert_eq!(oc_pty.program_status("openclaw"), Some(Working));

    emit_and_sync(
        &oc_pty,
        &mut oc_att,
        &mut oc_seq,
        &format!(
            "\x1b[2J\x1b[H openclaw tui - ws://127.0.0.1:18789 - agent main - session workbench-42\r\n\
             \x20user: inspect deployment\r\n\
             \r\n\
             \x20⠙ pondering… • 1s | connected\r\n\
             {footer80}\r\n\
             {border80}\r\n\
             \x20\r\n\
             {border80}"
        ),
    );
    assert_eq!(oc_pty.program_status("openclaw"), Some(Working));

    // Plugin approval centered overlay (`tui-plugin-approvals.ts`).
    emit_and_sync(
        &oc_pty,
        &mut oc_att,
        &mut oc_seq,
        &format!(
            "\x1b[2J\x1b[H openclaw tui - ws://127.0.0.1:18789 - agent main - session workbench-42\r\n\
             \x20plugin approval: Update deploy workflow\r\n\
             \x20Severity: Warning\r\n\
             \x20Tool: write_file\r\n\
             \x20Request: Modify deploy.yml\r\n\
             \r\n\
             \x20→ Allow once    Approve this change\r\n\
             \x20  Always allow  Approve matching future changes\r\n\
             \x20  Deny          Do not apply this change\r\n\
             \r\n\
             \x20⠹ running • 2s | connected\r\n\
             {footer80}\r\n\
             {border80}\r\n\
             \x20\r\n\
             {border80}"
        ),
    );
    assert_eq!(oc_pty.program_status("openclaw"), Some(Blocked));

    // Approval resolved -> streaming continues.
    emit_and_sync(
        &oc_pty,
        &mut oc_att,
        &mut oc_seq,
        &format!(
            "\x1b[2J\x1b[H openclaw tui - ws://127.0.0.1:18789 - agent main - session workbench-42\r\n\
             \x20plugin approval: allowed once\r\n\
             \r\n\
             \x20⠸ streaming • 3s | connected\r\n\
             {footer80}\r\n\
             {border80}\r\n\
             \x20\r\n\
             {border80}"
        ),
    );
    assert_eq!(oc_pty.program_status("openclaw"), Some(Working));

    // QuestionPrompt overlay (`question-prompt.ts` + `tui-questions.ts`).
    emit_and_sync(
        &oc_pty,
        &mut oc_att,
        &mut oc_seq,
        &format!(
            "\x1b[2J\x1b[H openclaw tui - ws://127.0.0.1:18789 - agent main - session workbench-42\r\n\
             Question 1/1 · Target environment\r\n\
             Which cluster should receive the rollout?\r\n\
             Expires in 58s\r\n\
             › 1. staging\r\n\
             \x20 2. production\r\n\
             \x20 3. Other…\r\n\
             \x20 Confirm answer\r\n\
             \x20 Skip\r\n\
             ↑/↓ or numbers select · Enter confirm · Esc collapse\r\n\
             \x20⠸ running • 4s | connected\r\n\
             {footer80}\r\n\
             \x20Question pending · 58s · /question to open\r\n\
             {border80}\r\n\
             \x20\r\n\
             {border80}"
        ),
    );
    assert_eq!(oc_pty.program_status("openclaw"), Some(Blocked));

    // User pressed Esc to collapse QuestionPrompt while question remains pending in dock.
    emit_and_sync(
        &oc_pty,
        &mut oc_att,
        &mut oc_seq,
        &format!(
            "\x1b[2J\x1b[H openclaw tui - ws://127.0.0.1:18789 - agent main - session workbench-42\r\n\
             \r\n\
             \x20⠸ running • 5s | connected\r\n\
             {footer80}\r\n\
             \x20Question pending · 54s · /question to open\r\n\
             {border80}\r\n\
             \x20\r\n\
             {border80}"
        ),
    );
    assert_eq!(oc_pty.program_status("openclaw"), Some(Blocked));

    // Question answered -> finishing context -> idle (with chat body quoting a busy status line!).
    emit_and_sync(
        &oc_pty,
        &mut oc_att,
        &mut oc_seq,
        &format!(
            "\x1b[2J\x1b[H openclaw tui - ws://127.0.0.1:18789 - agent main - session workbench-42\r\n\
             \x20Question: answered.\r\n\
             \r\n\
             \x20⠼ finishing context • 6s | connected\r\n\
             {footer80}\r\n\
             {border80}\r\n\
             \x20\r\n\
             {border80}"
        ),
    );
    assert_eq!(oc_pty.program_status("openclaw"), Some(Working));

    emit_and_sync(
        &oc_pty,
        &mut oc_att,
        &mut oc_seq,
        &format!(
            "\x1b[2J\x1b[H openclaw tui - ws://127.0.0.1:18789 - agent main - session workbench-42\r\n\
             \x20assistant: Example busy line: ⠋ streaming • 3s | connected\r\n\
             \x20connected | idle\r\n\
             {footer80}\r\n\
             {border80}\r\n\
             \x20\r\n\
             {border80}"
        ),
    );
    assert_eq!(
        oc_pty.program_status("openclaw"),
        Some(Idle),
        "chat body quoting a busy line must not override idle statusContainer"
    );

    // Turn 2 on narrowed 38-col terminal: wrapped statusContainer & wrapped footer, then Esc abort -> Idle, then disconnect -> None.
    oc_pty.resize(&oc_att, PtySize { rows: 24, cols: 38 }).unwrap();
    let border38 = rule(38);
    emit_and_sync(
        &oc_pty,
        &mut oc_att,
        &mut oc_seq,
        &format!(
            "\x1b[2J\x1b[H openclaw tui - local\r\n\
             \r\n\
             \x20⠋ twiddling thumbs… • 2s | gateway\r\n\
             \x20reconnected\r\n\
             \x20agent main | session workbench-42 |\r\n\
             \x20claude-sonnet-4-6 | deliver:off |\r\n\
             \x20tokens 1.4k/200k (1%)\r\n\
             {border38}\r\n\
             \x20\r\n\
             {border38}"
        ),
    );
    assert_eq!(oc_pty.program_status("openclaw"), Some(Working));

    emit_and_sync(
        &oc_pty,
        &mut oc_att,
        &mut oc_seq,
        &format!(
            "\x1b[2J\x1b[H openclaw tui - local\r\n\
             \x20run aborted\r\n\
             \x20connected | aborted\r\n\
             \x20agent main | session workbench-42 |\r\n\
             \x20claude-sonnet-4-6 | deliver:off |\r\n\
             \x20tokens 1.4k/200k (1%)\r\n\
             {border38}\r\n\
             \x20\r\n\
             {border38}"
        ),
    );
    assert_eq!(oc_pty.program_status("openclaw"), Some(Idle));

    emit_and_sync(
        &oc_pty,
        &mut oc_att,
        &mut oc_seq,
        &format!(
            "\x1b[2J\x1b[H openclaw tui - local\r\n\
             \x20gateway disconnected: closed |\r\n\
             \x20idle\r\n\
             \x20agent main | session workbench-42 |\r\n\
             \x20claude-sonnet-4-6 | deliver:off |\r\n\
             \x20tokens 1.4k/200k (1%)\r\n\
             {border38}\r\n\
             \x20\r\n\
             {border38}"
        ),
    );
    assert_eq!(oc_pty.program_status("openclaw"), None);

    drop(oc_att);
    let _ = oc_pty.stop();
}

struct TrackerHarness {
    tracker: ActivityTracker,
    size: PtySize,
    replay: VecDeque<u8>,
    next: u64,
}

impl TrackerHarness {
    fn new(size: PtySize) -> Self {
        Self {
            tracker: ActivityTracker::default(),
            size,
            replay: VecDeque::new(),
            next: 0,
        }
    }

    fn feed(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(1024) {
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
fn cli_workbench_activity_omp_openclaw_live_turns_fallbacks_redraw_and_isolation() {
    use ProgramStatus::{Blocked, Idle, Working};

    let t0 = Instant::now();

    // 1. OMP title-only fallback (`terminal.programStatus = false`, `tui.titleState = true`)
    //    must cover all 4 spinner styles + static `:`, attention `!`, idle `>`,
    //    ignore disabled `π: label`, and never allocate `vt100::Parser` on OSC-only streams.
    let mut title_h = TrackerHarness::new(DEFAULT_SIZE);
    for working_title in [
        "\x1b]0;π ⠋ my-repo\x07",
        "\x1b]0;π ◔ my-repo\x07",
        "\x1b]0;π ⠁ my-repo\x07",
        "\x1b]0;π / my-repo\x07",
        "\x1b]0;π : my-repo\x07",
        "\x1b]0;π ⠋\x07",
    ] {
        title_h.feed(working_title.as_bytes());
        assert_eq!(title_h.status_at("omp", t0), Some(Working), "title {working_title:?}");
        assert_eq!(title_h.status_at("openclaw", t0), None);
    }
    title_h.feed("\x1b]0;π ! my-repo\x07".as_bytes());
    assert_eq!(title_h.status_at("omp", t0 + Duration::from_millis(50)), Some(Blocked));
    title_h.feed("\x1b]0;π > my-repo\x07".as_bytes());
    assert_eq!(title_h.status_at("omp", t0 + Duration::from_millis(100)), Some(Idle));

    // Disabled `tui.titleState` (`π: my-repo`) after debounce window returns None without allocating screen.
    let t_disabled = t0 + Duration::from_secs(2);
    title_h.feed("\x1b]0;π: my-repo\x07".as_bytes());
    assert_eq!(title_h.status_at("omp", t_disabled), None);
    assert!(!title_h.tracker.has_screen_parser());

    // 2. OMP screen + OSC 9;4 fallback (`terminal.programStatus = false` AND `tui.titleState = false`).
    let mut omp_screen = TrackerHarness::new(DEFAULT_SIZE);
    let t1 = t_disabled + Duration::from_secs(1);

    // Idle band composer (` π  model` + `╰─ `) even when transcript quotes `⎋ Working…` above it.
    omp_screen.feed(
        "\x1b]0;π: shiju\x07\x1b[2J\x1b[H\
         assistant: previous row said ⎋ Working…\r\n\
         \x20π  claude-sonnet-4-6  ~/worker/code/shiju  main\r\n\
         ╰─ "
        .as_bytes(),
    );
    assert_eq!(omp_screen.status_at("omp", t1), Some(Idle));
    assert_eq!(omp_screen.status_at("openclaw", t1), None);

    // Active working row (`  ⎋ Working…`) above composer + transient clear-screen redraw debounce (<700ms).
    let t2 = t1 + Duration::from_secs(1);
    omp_screen.feed(
        "\x1b[2J\x1b[H\
         \x20\x20⎋ Working…                                            42.1 tok/s\r\n\
         \x20⠋ 3s  claude-sonnet-4-6  ~/worker/code/shiju  main\r\n\
         ╰─ "
        .as_bytes(),
    );
    assert_eq!(omp_screen.status_at("omp", t2), Some(Working));

    // Mid-redraw blank clear holds Working at +200ms and expires at +700ms without leaking to openclaw.
    omp_screen.feed(b"\x1b[2J");
    assert_eq!(omp_screen.status_at("omp", t2 + Duration::from_millis(200)), Some(Working));
    assert_eq!(omp_screen.status_at("openclaw", t2 + Duration::from_millis(200)), None);
    assert_eq!(omp_screen.status_at("omp", t2 + Duration::from_millis(700)), None);

    // ApprovalDialogComponent & AskDialogComponent override OSC 9;4;3 InProgress as Blocked.
    let t3 = t2 + Duration::from_secs(2);
    omp_screen.feed(
        "\x1b]9;4;3\x07\x1b[2J\x1b[H\
         ╭─ Run bash ─────────────────────────────────────────╮\r\n\
         │ ❯ Approve                                          │\r\n\
         │   Deny                                             │\r\n\
         │ ↑/↓ choose · ↵ select · y approve · ⎋ deny         │\r\n\
         ╰────────────────────────────────────────────────────╯\r\n\
         ╰─ "
        .as_bytes(),
    );
    assert_eq!(omp_screen.status_at("omp", t3), Some(Blocked));

    // Collapsed AskDialog hidden row -> Blocked.
    omp_screen.feed(
        "\x1b[2J\x1b[H\
         \x20π  claude-sonnet-4-6  main\r\n\
         Ask hidden: Which target environment? · ↵ show · ⎋ cancel"
            .as_bytes(),
    );
    assert_eq!(omp_screen.status_at("omp", t3 + Duration::from_millis(50)), Some(Blocked));

    // Narrow 36-col ASCII preset working -> idle recovery (`\x1b]9;4;0;\x07`).
    omp_screen.resize(PtySize { rows: 20, cols: 36 });
    omp_screen.feed(
        "\x1b]9;4;0;\x07\x1b[2J\x1b[H\
         \x20\x20Esc Working...\r\n\
         \x20[|] 1s / claude-sonnet-4-6\r\n\
         ╰─ "
        .as_bytes(),
    );
    let t4 = t3 + Duration::from_secs(1);
    assert_eq!(omp_screen.status_at("omp", t4), Some(Working));

    omp_screen.feed(
        "\x1b[2J\x1b[H\
         \x20π / claude-sonnet-4-6 / main\r\n\
         ╰─ "
        .as_bytes(),
    );
    assert_eq!(omp_screen.status_at("omp", t4 + Duration::from_millis(50)), Some(Idle));

    // 3. OpenClaw local mode (`--local` / bare `openclaw` -> `local ready | idle`)
    //    and bare unconfigured `@clack/prompts` onboarding prompt (`Blocked`), plus redraw debounce.
    let mut oc_h = TrackerHarness::new(DEFAULT_SIZE);
    let border80 = rule(80);
    let t5 = t4 + Duration::from_secs(1);

    // Unconfigured bare `openclaw` onboarding choice prompt -> Blocked.
    oc_h.feed(
        "\x1b[2J\x1b[H\
         ┌  OpenClaw Onboarding\r\n\
         │\r\n\
         ◆  Select inference setup mode\r\n\
         │  ● Local embedded runtime\r\n\
         │  ○ Connect to existing Gateway\r\n\
         │  ↑/↓ option\r\n\
         └"
        .as_bytes(),
    );
    assert_eq!(oc_h.status_at("openclaw", t5), Some(Blocked));
    assert_eq!(oc_h.status_at("omp", t5), None);

    // `--local` startup (`starting local runtime | idle`) -> None, then `local ready | idle` -> Idle.
    oc_h.feed(
        format!(
            "\x1b[2J\x1b[H openclaw tui - local - agent main - session main\r\n\
             \x20starting local runtime | idle\r\n\
             \x20agent main | session main | gpt-5 | deliver:off | tokens ?\r\n\
             {border80}\r\n\
             \x20\r\n\
             {border80}"
        )
        .as_bytes(),
    );
    assert_eq!(oc_h.status_at("openclaw", t5 + Duration::from_millis(50)), None);

    oc_h.feed(
        format!(
            "\x1b[2J\x1b[H openclaw tui - local - agent main - session main\r\n\
             \r\n\
             \x20⠋ running • 1s | local ready\r\n\
             \x20agent main | session main | gpt-5 | deliver:off | tokens ?\r\n\
             {border80}\r\n\
             \x20\r\n\
             {border80}"
        )
        .as_bytes(),
    );
    let t6 = t5 + Duration::from_secs(1);
    assert_eq!(oc_h.status_at("openclaw", t6), Some(Working));

    // Transient clear-screen redraw holds Working <700ms and settles immediately when `local ready | idle` arrives.
    oc_h.feed(b"\x1b[2J");
    assert_eq!(oc_h.status_at("openclaw", t6 + Duration::from_millis(150)), Some(Working));
    oc_h.feed(
        format!(
            "\x1b[H openclaw tui - local - agent main - session main\r\n\
             \x20local ready | idle\r\n\
             \x20agent main | session main | gpt-5 | deliver:off | tokens 320/128k (0%)\r\n\
             {border80}\r\n\
             \x20\r\n\
             {border80}"
        )
        .as_bytes(),
    );
    assert_eq!(oc_h.status_at("openclaw", t6 + Duration::from_millis(200)), Some(Idle));
}

#[test]
fn cli_workbench_activity_omp_openclaw_live_turns_current_dock_only() {
    use ProgramStatus::{Blocked, Idle, Working};

    let now = Instant::now();
    let mut omp = TrackerHarness::new(DEFAULT_SIZE);
    for body in [
        "  Esc Working...",
        "  ⠋ 3s / model",
        "assistant: y approve · ⎋ deny",
        "Ask hidden: old question · ↵ show · ⎋ cancel",
    ] {
        omp.feed(format!("\x1b[2J\x1b[H{body}").as_bytes());
        assert_eq!(omp.status_at("omp", now), None, "{body}");
        omp.feed("\r\n π / model / main\r\n╰─ ".as_bytes());
        assert_eq!(omp.status_at("omp", now), Some(Idle), "{body}");
    }
    for (state, expected) in [("working", Working), ("blocked", Blocked), ("idle", Idle)] {
        for part in format!("\x1b]7501;state={state}:app=omp\x1b\\").as_bytes().chunks(3) {
            omp.feed(part);
        }
        assert_eq!(omp.status_at("omp", now), Some(expected));
        assert_eq!(omp.status_at("openclaw", now), None);
    }

    let mut oc = TrackerHarness::new(DEFAULT_SIZE);
    oc.feed("gateway log\r\n│  ↑/↓ option\r\n└".as_bytes());
    assert_eq!(oc.status_at("openclaw", now), None);
    let border = rule(80);
    let quote = "plugin approval: old request\r\nSeverity: Warning\r\n→ Allow once";
    for (status, expected) in [
        ("⠋ queued… • 1s | connected", None),
        ("⠋ running • 1s | connecting", None),
        ("⠋ streaming • 2s | disconnected", None),
        ("connected | abort failed", None),
        ("connected | idle", Some(Idle)),
        ("⠋ running • 3s | connected", Some(Working)),
        ("connected | aborted", Some(Idle)),
    ] {
        let frame = format!(
            "\x1b[2J\x1b[H openclaw tui - local\r\n{quote}\r\nassistant: resolved\r\n\
             {status}\r\n agent main | session main | gpt-5 | deliver:off | tokens ?\r\n\
             {border}\r\n{quote}\r\n{border}"
        );
        for part in frame.as_bytes().chunks(17) {
            oc.feed(part);
        }
        assert_eq!(oc.status_at("openclaw", now), expected, "{status}");
        assert_eq!(oc.status_at("omp", now), None);
    }
}
