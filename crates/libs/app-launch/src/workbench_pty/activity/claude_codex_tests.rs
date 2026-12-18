use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use crate::{
    host,
    request::LaunchMaterial,
    workbench_pty::{ProgramStatus, PtySize, REPLAY_CAPACITY, WorkbenchPty},
};

use super::super::ActivityTracker;

const DEFAULT_SIZE: PtySize = PtySize { rows: 24, cols: 80 };

struct Harness {
    tracker: ActivityTracker,
    size: PtySize,
    replay: VecDeque<u8>,
    next: u64,
}

impl Harness {
    fn new(size: PtySize) -> Self {
        Self {
            tracker: ActivityTracker::default(),
            size,
            replay: VecDeque::new(),
            next: 0,
        }
    }

    fn feed(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8192) {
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
fn cli_workbench_activity_claude_and_codex_screen_fallback_and_negatives() {
    use ProgramStatus::{Blocked, Idle, Working};

    let t0 = Instant::now();
    let step = |secs: u64| t0 + Duration::from_secs(secs);

    // === Part A: Claude multi-turn lifecycle without status title & with project-name title ===
    let mut claude = Harness::new(DEFAULT_SIZE);

    // 1. Untrusted workspace dialog on launch (no OSC title yet) -> Blocked.
    claude.feed(
        "\x1b[2J\x1b[1;1HAccessing workspace: /workspace/demo\r\n\
         Quick safety check: Is this a project you created or one you trust?\r\n\
         \r\n\
         ❯ No, exit\r\n\
           Yes, I trust this folder\r\n\
         \r\n\
         Enter to confirm · Esc to cancel"
            .as_bytes(),
    );
    assert_eq!(claude.status_at("claude", step(0)), Some(Blocked));
    assert_eq!(claude.status_at("shell", step(0)), None);

    // 2. Bypass permissions safety warning dialog with ordinary project directory title -> Blocked.
    claude.feed(
        "\x1b]0;demo-project\x07\x1b[2J\x1b[1;1H\
         WARNING: Claude Code running in Bypass Permissions mode\r\n\
         By proceeding, you accept all responsibility for actions taken.\r\n\
         \r\n\
         ❯ No, exit\r\n\
           Yes, I accept"
            .as_bytes(),
    );
    assert_eq!(claude.status_at("claude", step(1)), Some(Blocked));

    // 3. Turn 1 Ready composer box under ordinary project title -> Idle.
    let rule = "─".repeat(80);
    claude.feed(
        format!(
            "\x1b[2J\x1b[1;1HClaude Code v2.1.332\r\n\
             \x1b[20;1H{rule}\r\n\
             \x1b[21;1H❯ \r\n\
             \x1b[22;1H{rule}\r\n\
             \x1b[23;1H  ⏵⏵ bypass permissions on (shift+tab to cycle)"
        )
        .as_bytes(),
    );
    assert_eq!(claude.status_at("claude", step(2)), Some(Idle));
    // Claude composer must not bleed into Codex or unknown apps.
    assert_eq!(claude.status_at("codex", step(2)), None);
    assert_eq!(claude.status_at("gemini", step(2)), None);

    // 4. Turn 1 Working: active Claude spinner above composer box -> Working.
    claude.feed(
        format!(
            "\x1b[2J\x1b[2;1H❯ inspect terminal state parser\r\n\
             \x1b[18;1H✻ Reading files… (3s · ↓ 420 tokens · esc to interrupt)\r\n\
             \x1b[20;1H{rule}\r\n\
             \x1b[21;1H❯ \r\n\
             \x1b[22;1H{rule}\r\n\
             \x1b[23;1H  ⏵⏵ bypass permissions on (shift+tab to cycle) · esc to interrupt"
        )
        .as_bytes(),
    );
    assert_eq!(claude.status_at("claude", step(3)), Some(Working));

    // 5. Turn 1 AskUserQuestion interactive form replaces composer -> Blocked.
    claude.feed(
        format!(
            "\x1b[2J\x1b[2;1H❯ inspect terminal state parser\r\n\
             \x1b[13;1H{rule}\r\n\
             \x1b[14;1H ☐ Approach\r\n\
             \x1b[15;1HWhich fallback layer should take precedence?\r\n\
             \x1b[17;1H❯ 1. OSC protocol first\r\n\
             \x1b[18;1H  2. Screen footer first\r\n\
             \x1b[19;1H  3. Type something.\r\n\
             \x1b[21;1H  4. Chat about this\r\n\
             \x1b[23;1HEnter to select · Tab/Arrow keys to navigate · Esc to cancel"
        )
        .as_bytes(),
    );
    assert_eq!(claude.status_at("claude", step(4)), Some(Blocked));

    // 6. Turn 1 MCP tool permission prompt -> Blocked, then resume Working, then user cancel -> Idle.
    claude.feed(
        format!(
            "\x1b[2J\x1b[15;1H{rule}\r\n\
             \x1b[16;1H Tool use: mcp__github__create_issue\r\n\
             \x1b[18;1H Do you want to proceed?\r\n\
             \x1b[19;1H ❯ 1. Yes\r\n\
             \x1b[20;1H   2. Yes, and don't ask again for mcp__github__create_issue\r\n\
             \x1b[21;1H   3. No\r\n\
             \x1b[23;1H Esc to cancel · Tab to amend"
        )
        .as_bytes(),
    );
    assert_eq!(claude.status_at("claude", step(5)), Some(Blocked));

    // Resume Working with spinner-only inline frame (before composer redraw).
    claude.feed(
        "\x1b[2J\x1b[2;1H❯ inspect terminal state parser\r\n\
         \x1b[4;1H✢ Running MCP check… (1s · esc to interrupt)"
            .as_bytes(),
    );
    assert_eq!(claude.status_at("claude", step(6)), Some(Working));

    // User cancels with Esc -> Interrupted + Turn 2 composer ready with body quoting trigger phrases!
    claude.feed(
        format!(
            "\x1b[2J\x1b[2;1H❯ explain \"esc to interrupt\" and \"Do you want to proceed?\"\r\n\
             \x1b[4;1H⏺ While busy Claude displays `esc to interrupt` in the footer.\r\n\
             \x1b[5;1H  For untrusted folders it asks `Yes, I trust this folder` or `Do you want to proceed?`.\r\n\
             \x1b[7;1H{rule}\r\n\
             \x1b[8;1H❯ \r\n\
             \x1b[9;1H{rule}\r\n\
             \x1b[10;1H  ? for shortcuts"
        )
        .as_bytes(),
    );
    assert_eq!(claude.status_at("claude", step(7)), Some(Idle));

    // Ambiguous partial frame with quoted triggers in prose body and no active prompt/spinner -> None.
    claude.feed(
        "\x1b[2J\x1b[2;1H⏺ Quoted phrases like \"esc to interrupt\" and \"Do you want to proceed?\" in docs.\r\n\
         \x1b[4;1H  Rendering markdown summary table..."
            .as_bytes(),
    );
    assert_eq!(claude.status_at("claude", step(9)), None);

    // === Part B: Codex (--no-alt-screen) multi-turn lifecycle without status title & with project title ===
    let mut codex = Harness::new(DEFAULT_SIZE);

    // 1. Directory trust prompt in inline (--no-alt-screen) top rows -> Blocked.
    codex.feed(
        "\x1b]0;shiju\x07\x1b[2J\x1b[1;1H> You are in /workspace/shiju\r\n\
         \r\n\
           Do you trust the contents of this directory? Working with untrusted\r\n\
           contents comes with higher risk of prompt injection.\r\n\
         \r\n\
         › 1. Yes, continue\r\n\
           2. No, quit\r\n\
         \r\n\
           Press enter to continue"
            .as_bytes(),
    );
    assert_eq!(codex.status_at("codex", step(0)), Some(Blocked));
    assert_eq!(codex.status_at("shell", step(0)), None);

    // 2. Inline (--no-alt-screen) Idle composer at rows 4..7 with blank rows 8..24 below -> Idle.
    codex.feed(
        "\x1b[2J\x1b[1;1HOpenAI Codex (v0.179.0)\r\n\
         \x1b[4;1H› Ask Codex to do anything\r\n\
         \x1b[6;1H  ? for shortcuts                                            100% context left"
            .as_bytes(),
    );
    assert_eq!(codex.status_at("codex", step(1)), Some(Idle));
    assert_eq!(codex.status_at("claude", step(1)), None);

    // 3. Turn 1 Working: active status indicator above composer (composer still rendered below!) -> Working.
    codex.feed(
        "\x1b[2J\x1b[1;1H▌ check workbench status fallback\r\n\
         \x1b[3;1H• Working (2s • esc to interrupt)\r\n\
         \x1b[5;1H› Ask Codex to do anything\r\n\
         \x1b[7;1H  ? for shortcuts                                             94% context left"
            .as_bytes(),
    );
    assert_eq!(codex.status_at("codex", step(2)), Some(Working));

    // 4. Turn 1 request_user_input question form (footer contains BOTH `enter to submit answer`
    //    AND `| esc to interrupt` — must classify as Blocked, NEVER Working!).
    codex.feed(
        "\x1b[2J\x1b[1;1H▌ check workbench status fallback\r\n\
         \x1b[4;1H  Question 1/1 (1 unanswered)\r\n\
         \x1b[5;1H  Choose target platform.\r\n\
         \x1b[7;1H  › 1. macOS  Primary workbench target.\r\n\
         \x1b[8;1H    2. Linux  Headless target.\r\n\
         \x1b[10;1H  tab to add notes | enter to submit answer | esc to interrupt"
            .as_bytes(),
    );
    assert_eq!(codex.status_at("codex", step(3)), Some(Blocked));

    // 5. Turn 1 approval overlay (`Press enter to confirm or esc to cancel`) -> Blocked.
    codex.feed(
        "\x1b[2J\x1b[1;1H▌ check workbench status fallback\r\n\
         \x1b[4;1H  Would you like to grant these permissions?\r\n\
         \x1b[6;1H  Reason: need network access\r\n\
         \x1b[8;1H› 1. Yes, grant these permissions for this turn (y)\r\n\
         \x1b[9;1H  2. No, continue without permissions (d)\r\n\
         \x1b[11;1H  Press enter to confirm or esc to cancel"
            .as_bytes(),
    );
    assert_eq!(codex.status_at("codex", step(4)), Some(Blocked));

    // 6. Turn 2 Working -> finished response quoting `esc to interrupt`, `Action Required`,
    //    and `Do you trust the contents of this directory?` right above Idle composer -> Idle!
    codex.feed(
        "\x1b[2J\x1b[1;1H▌ summarize status triggers\r\n\
         \x1b[3;1H• Working (0s • esc to interrupt)\r\n\
         \x1b[5;1H› \r\n\
         \x1b[7;1H  tab to queue message                                        90% context left"
            .as_bytes(),
    );
    assert_eq!(codex.status_at("codex", step(5)), Some(Working));

    codex.feed(
        "\x1b[2J\x1b[1;1H▌ summarize status triggers\r\n\
         \x1b[3;1H• Codex prints \"esc to interrupt\" while busy, sets title \"Action Required\",\r\n\
         \x1b[4;1H  and asks \"Do you trust the contents of this directory?\" on new folders.\r\n\
         \x1b[6;1H› Ask Codex to do anything\r\n\
         \x1b[8;1H  ? for shortcuts                                             88% context left"
            .as_bytes(),
    );
    assert_eq!(codex.status_at("codex", step(6)), Some(Idle));

    // 7. Ambiguous non-prompt frame with body quotes only -> None after debounce window.
    codex.feed(
        "\x1b[2J\x1b[1;1H• Codex prints \"esc to interrupt\" and \"Action Required\" in docs.\r\n\
         \x1b[3;1H  Formatting markdown output..."
            .as_bytes(),
    );
    assert_eq!(codex.status_at("codex", step(8)), None);
}

#[test]
fn cli_workbench_activity_claude_and_codex_priority_menus_history_narrow_and_pty() {
    use ProgramStatus::{Blocked, Idle, Working};

    let t0 = Instant::now();
    let step = |secs: u64| t0 + Duration::from_secs(secs);

    // 1. OSC-only status titles do NOT allocate vt100::Parser, while strong bottom Blocked
    //    confirmation panels override a stale Working title for both Claude and Codex.
    let mut claude = Harness::new(DEFAULT_SIZE);
    claude.feed(b"\x1b]2;\xe2\x97\x90 Thinking\x07");
    assert_eq!(claude.status_at("claude", step(0)), Some(Working));
    assert!(!claude.tracker.has_screen_parser());

    // Stale Working title `\x1b]2;◐ Thinking\x07` stays set, but bottom shows MCP permission confirmation:
    claude.feed(
        "\x1b[2J\x1b[16;1HDo you want to proceed?\r\n\
         \x1b[18;1H❯ 1. Yes\r\n\
         \x1b[19;1H  2. No\r\n\
         \x1b[21;1HEsc to cancel · Tab to amend"
            .as_bytes(),
    );
    assert_eq!(claude.status_at("claude", step(1)), Some(Blocked));

    let mut codex = Harness::new(DEFAULT_SIZE);
    codex.feed("\x1b]2;⠋ Codex running\x07".as_bytes());
    assert_eq!(codex.status_at("codex", step(0)), Some(Working));
    assert!(!codex.tracker.has_screen_parser());

    // Stale Working title stays set, but bottom shows MCP server elicitation form -> Blocked!
    codex.feed(
        "\x1b[2J\x1b[14;1H  Field 1/1 (1 required unanswered)\r\n\
         \x1b[15;1H  Allow Calendar to create an event\r\n\
         \x1b[18;1H  › 1. Allow   Run the tool and continue.\r\n\
         \x1b[19;1H    2. Cancel  Cancel this tool call\r\n\
         \x1b[22;1H  enter to submit | esc to cancel"
            .as_bytes(),
    );
    assert_eq!(codex.status_at("codex", step(1)), Some(Blocked));

    // 2. History / transcript review overlays and ordinary model selection menus must NOT produce
    //    false Working, false Blocked, or false Idle even when historical triggers appear above.
    claude.feed(
        "\x1b]0;project\x07\x1b[2J\
         \x1b[2;1H✻ Thinking… (4s · esc to interrupt)\r\n\
         \x1b[4;1HDo you want to proceed?\r\n\
         \x1b[23;1HShowing detailed transcript · ctrl+o to toggle · ↑/↓ to scroll · ? for shortcuts"
            .as_bytes(),
    );
    assert_eq!(claude.status_at("claude", step(3)), None);

    // Claude `/model` picker (`Select model` + `Enter to confirm · Esc to cancel`) -> None.
    claude.feed(
        "\x1b[2J\x1b[12;1HSelect model\r\n\
         \x1b[13;1HYour pick is the default for new sessions. For other models, use --model.\r\n\
         \x1b[15;1H❯ 1. Default (recommended)  Sonnet 4.6 · Best for everyday tasks\r\n\
         \x1b[16;1H  2. Opus                   Opus 4.6 · Most capable for complex work\r\n\
         \x1b[19;1HEnter to confirm · ←/→ to adjust · Esc to cancel"
            .as_bytes(),
    );
    assert_eq!(claude.status_at("claude", step(4)), None);

    // Codex transcript pager (`/ T R A N S C R I P T /` + `q to quit`) and `reverse-i-search:` -> None.
    codex.feed(
        "\x1b]0;project\x07\x1b[2J\
         \x1b[1;1H/ T R A N S C R I P T / / / / / / / / /\r\n\
         \x1b[3;1H• Working (2s • esc to interrupt)\r\n\
         \x1b[5;1HWould you like to grant these permissions?\r\n\
         \x1b[22;1H───────────────────────────────── 100% ─\r\n\
         \x1b[23;1H ↑/↓ to scroll   pgup/pgdn to page\r\n\
         \x1b[24;1H q to quit   esc to edit prev"
            .as_bytes(),
    );
    assert_eq!(codex.status_at("codex", step(3)), None);

    codex.feed(
        "\x1b[2J\x1b[5;1H› cargo test\r\n\
         \x1b[7;1H  reverse-i-search: cargo  enter accept · esc cancel"
            .as_bytes(),
    );
    assert_eq!(codex.status_at("codex", step(4)), None);

    // Codex `/model` and `/approvals` ordinary menus (`Press enter to confirm or esc to go back`) -> None.
    codex.feed(
        "\x1b[2J\x1b[12;1H  Select Model and Effort\r\n\
         \x1b[14;1H› 1. gpt-5.1-codex (current)  Optimized for Codex.\r\n\
         \x1b[15;1H  2. gpt-5.1-codex-mini       Faster model.\r\n\
         \x1b[17;1H  Press enter to confirm or esc to go back"
            .as_bytes(),
    );
    assert_eq!(codex.status_at("codex", step(5)), None);

    // 3. Narrow terminal window (36 cols) line-wrapping & truncation for Working and Blocked.
    let narrow = PtySize { rows: 18, cols: 36 };
    claude.resize(narrow);
    claude.feed(
        "\x1b[2J\x1b[10;1H✻ Analyzing module… (12s · esc to\r\n\
         \x1b[11;1H  interrupt)\r\n\
         \x1b[13;1H────────────────────────────────────\r\n\
         \x1b[14;1H❯ \r\n\
         \x1b[15;1H────────────────────────────────────\r\n\
         \x1b[16;1H  ? for shortcuts"
            .as_bytes(),
    );
    assert_eq!(claude.status_at("claude", step(6)), Some(Working));

    codex.resize(narrow);
    codex.feed(
        "\x1b[2J\x1b[8;1H• Working (12s • esc to\r\n\
         \x1b[9;1H  interrupt)\r\n\
         \x1b[11;1H› Ask Codex to do anything\r\n\
         \x1b[13;1H  ? for shortcuts"
            .as_bytes(),
    );
    assert_eq!(codex.status_at("codex", step(6)), Some(Working));

    codex.feed(
        "\x1b[2J\x1b[8;1H  Would you like to make edits?\r\n\
         \x1b[10;1H› 1. Yes, proceed (y)\r\n\
         \x1b[11;1H  2. No (esc)\r\n\
         \x1b[13;1H  Press enter to confirm or\r\n\
         \x1b[14;1H  esc to cancel"
            .as_bytes(),
    );
    assert_eq!(codex.status_at("codex", step(7)), Some(Blocked));

    // 4. End-to-end real WorkbenchPty stream without status title.
    let root = tempfile::tempdir().unwrap();
    let cwd = root.path().canonicalize().unwrap();
    let cmd = host::command(
        LaunchMaterial {
            program: "/bin/sh".into(),
            cwd: cwd.clone(),
            args: vec![
                "-c".into(),
                "printf '\\033]0;repo\\007\\033[2J\\033[4;1H• Working (1s • esc to interrupt)\\033[6;1H› Ask Codex to do anything\\033[8;1H  ? for shortcuts   99%% context left'"
                    .into(),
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
    while !String::from_utf8_lossy(&buf).contains("context left") {
        let rem = deadline.saturating_duration_since(Instant::now());
        assert!(!rem.is_zero(), "timed out waiting for pty frame");
        let out = pty.read(&mut attachment, rem).unwrap();
        buf.extend(out.bytes);
    }
    assert_eq!(pty.program_status("codex"), Some(Working));
    assert_eq!(pty.program_status("claude"), None);
    assert_eq!(pty.program_status("shell"), None);

    // Confirm explicit Idle title still converges on real WorkbenchPty:
    let mut idle_check = Harness::new(DEFAULT_SIZE);
    idle_check.feed("\x1b]2;✳ Ready\x07".as_bytes());
    assert_eq!(idle_check.status_at("claude", step(0)), Some(Idle));
    assert_eq!(idle_check.status_at("codex", step(0)), Some(Idle));
}
