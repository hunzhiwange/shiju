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
const NARROW_SIZE: PtySize = PtySize { rows: 24, cols: 30 };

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
        Self {
            tracker: ActivityTracker::default(),
            size,
            replay: VecDeque::new(),
            next: 0,
        }
    }

    fn feed(&mut self, frame: &str) {
        for chunk in frame.as_bytes().chunks(4096) {
            self.tracker.observe(chunk, self.size);
            let discard = (self.replay.len() + chunk.len()).saturating_sub(REPLAY_CAPACITY);
            self.replay.drain(..discard);
            self.replay.extend(chunk);
            self.next += chunk.len() as u64;
        }
    }

    fn status_at(&mut self, app_id: &str, now: Instant) -> Option<ProgramStatus> {
        self.tracker.status_at(app_id, self.size, &self.replay, self.next, now)
    }
}

fn render_lines(alt_screen: bool, cols: u16, lines: &[&str]) -> String {
    let mut out = String::new();
    if alt_screen {
        out.push_str("\x1b[?1049h");
    }
    out.push_str("\x1b[2J\x1b[H");
    let total = lines.len();
    for (idx, line) in lines.iter().enumerate() {
        out.push_str(line);
        if idx + 1 < total {
            out.push_str("\r\n");
        }
    }
    let _ = cols;
    out
}

fn rule(ch: char, width: usize) -> String {
    std::iter::repeat_n(ch, width).collect()
}

fn pi_working_border(spinner: char, label: &str, width: usize) -> String {
    let prefix = format!("── {spinner} {label} ");
    let used = prefix.chars().count();
    let tail = width.saturating_sub(used).max(2);
    format!("{prefix}{}", rule('─', tail))
}

fn kimi_editor_box(prompt_line: &str, inner_width: usize) -> [String; 3] {
    let top = format!(" ╭{}╮", rule('─', inner_width));
    let text_width = prompt_line.chars().count();
    let pad = inner_width.saturating_sub(text_width + 2);
    let mid = format!(" │ >{prompt_line}{}│", " ".repeat(pad));
    let bot = format!(" ╰{}╯", rule('─', inner_width));
    [top, mid, bot]
}

#[test]
fn cli_workbench_activity_pi_and_kimi_live_turns() {
    use ProgramStatus::{Blocked, Idle, Working};

    // --- 1. Pi live multi-turn session over real WorkbenchPty ---
    let mut pi_pty = LivePtyHarness::spawn(DEFAULT_SIZE);
    let border80 = rule('─', 80);

    // Startup screen: Pi header contains static "escape interrupt" hint, empty editor, and stats footer.
    let pi_startup = format!(
        "\x1b]0;π - shiju\x07{}",
        render_lines(
            true,
            80,
            &[
                " ▀▄▀  v1.7.0",
                " ▄▀▄  escape interrupt · ctrl+c/ctrl+d clear/exit · / commands · ! bash",
                " Welcome to pi, the minimal coding agent.",
                "",
                &border80,
                " ",
                &border80,
                "~/worker/code/shiju (main)",
                "0.0%/200k (auto)                                              claude-sonnet-4-5",
            ],
        )
    );

    // Turn 1 Working: embedded status in CustomEditor top border.
    let pi_turn1_working = render_lines(
        true,
        80,
        &[
            " user: check build script",
            "",
            &pi_working_border('⠋', "Working", 80),
            " ",
            &border80,
            "~/worker/code/shiju (main)",
            "1.2%/200k (auto)                                              claude-sonnet-4-5",
        ],
    );
    pi_pty.send(&pi_turn1_working);
    assert_eq!(pi_pty.status("pi"), Some(Working));
    assert_eq!(pi_pty.status("kimi"), None);

    // Confirm startup screen with static "escape interrupt" hint resolves to Idle (not Working).
    pi_pty.send(&pi_startup);
    assert_eq!(pi_pty.status("pi"), Some(Idle));
    assert_eq!(pi_pty.status("kimi"), None);
    pi_pty.send(&pi_turn1_working);
    assert_eq!(pi_pty.status("pi"), Some(Working));

    // Mid-turn Blocked: ExtensionSelectorComponent confirmation replaces editor slot.
    let pi_turn1_confirm = render_lines(
        true,
        80,
        &[
            " user: check build script",
            " assistant: requesting confirmation before running cleanup",
            "",
            &border80,
            "",
            " Allow command execution?",
            " rm -rf target/tmp-check",
            "",
            " → Yes",
            "   No",
            "",
            " ↑↓ navigate  enter select  escape/ctrl+c cancel",
            "",
            &border80,
            "~/worker/code/shiju (main)",
            "1.5%/200k (auto)                                              claude-sonnet-4-5",
        ],
    );
    pi_pty.send(&pi_turn1_confirm);
    assert_eq!(pi_pty.status("pi"), Some(Blocked));
    assert_eq!(pi_pty.status("kimi"), None);

    // Turn 1 settles to Idle: assistant prose includes "Working" and historical approval text above editor.
    let pi_turn1_done = render_lines(
        true,
        80,
        &[
            " Allow command execution? Yes",
            " ↑↓ navigate  enter select  escape/ctrl+c cancel",
            " Working tree check passed: Working directory has no stale files.",
            "",
            &border80,
            " ",
            &border80,
            "~/worker/code/shiju (main)",
            "↑2.1k ↓420 2.4%/200k (auto)                                   claude-sonnet-4-5",
        ],
    );
    pi_pty.send(&pi_turn1_done);
    assert_eq!(pi_pty.status("pi"), Some(Idle));

    // Turn 2 Working under narrow terminal resize (30 cols), then user cancel converges to Idle.
    pi_pty.resize(NARROW_SIZE);
    let border30 = rule('─', 30);
    let pi_turn2_narrow_working = render_lines(
        true,
        30,
        &[
            " user: summarize changes",
            &pi_working_border('⠸', "Working", 30),
            " ",
            &border30,
            "~/worker/code/shiju (main)",
            "3.0%/200k (auto)  claude-sonn",
        ],
    );
    pi_pty.send(&pi_turn2_narrow_working);
    assert_eq!(pi_pty.status("pi"), Some(Working));

    let pi_turn2_cancelled = render_lines(
        true,
        30,
        &[
            " user: summarize changes",
            " Operation aborted",
            &border30,
            " ",
            &border30,
            "~/worker/code/shiju (main)",
            "3.0%/200k (auto)  claude-sonn",
        ],
    );
    pi_pty.send(&pi_turn2_cancelled);
    assert_eq!(pi_pty.status("pi"), Some(Idle));

    // --- 2. Kimi Code live multi-turn session over real WorkbenchPty ---
    let mut kimi_pty = LivePtyHarness::spawn(DEFAULT_SIZE);
    let [ed_top80, ed_mid80, ed_bot80] = kimi_editor_box("", 76);
    let kimi_rule78 = format!(" {}", rule('─', 78));

    // Startup screen with WelcomeComponent logo + decorative moon art in welcome area: must be Idle, not Working.
    let kimi_startup = format!(
        "\x1b]0;Kimi Code\x07{}",
        render_lines(
            false,
            80,
            &[
                &format!(" ╭{}╮", rule('─', 76)),
                &format!(" │  ▐█▛█▛█▌  Welcome to Kimi Code! 🌙 ☾{}│", " ".repeat(37)),
                &format!(" │  ▐█████▌  Send /help for help information.{}│", " ".repeat(31)),
                &format!(" │  Directory: ~/worker/code/shiju{}│", " ".repeat(42)),
                &format!(" ╰{}╯", rule('─', 76)),
                "",
                &ed_top80,
                &ed_mid80,
                &ed_bot80,
                " auto  kimi-k2.5 thinking  ~/worker/code/shiju",
                "                                                      context: 0% (0/200k)",
            ],
        )
    );
    kimi_pty.send(&kimi_startup);
    assert_eq!(kimi_pty.status("kimi"), Some(Idle));
    assert_eq!(kimi_pty.status("pi"), None);

    // Turn 1 Working (phase A: dynamic moon spinner in activity row above editor; phase B: braille Working for 3s).
    let kimi_turn1_moon = render_lines(
        false,
        80,
        &[
            " ❯ inspect status handling",
            "",
            "  🌒 · Tip: ctrl-s to add guidance without waiting for the turn to finish",
            &ed_top80,
            &ed_mid80,
            &ed_bot80,
            " auto  kimi-k2.5 thinking  ~/worker/code/shiju",
            "                                                    context: 6% (12k/200k)",
        ],
    );
    kimi_pty.send(&kimi_turn1_moon);
    assert_eq!(kimi_pty.status("kimi"), Some(Working));
    assert_eq!(kimi_pty.status("pi"), None);

    let kimi_turn1_braille = render_lines(
        false,
        80,
        &[
            " ❯ inspect status handling",
            "",
            "  ⠹ Working for 4s · Tip: /tasks to check agent activity and background tasks",
            &ed_top80,
            &ed_mid80,
            &ed_bot80,
            " auto  kimi-k2.5 thinking  ~/worker/code/shiju",
            "                                                    context: 8% (16k/200k)",
        ],
    );
    kimi_pty.send(&kimi_turn1_braille);
    assert_eq!(kimi_pty.status("kimi"), Some(Working));

    // Mid-turn Blocked: Plan review ApprovalPanelComponent (reachable even under --auto in Plan mode).
    let kimi_plan_approval = render_lines(
        false,
        80,
        &[
            " ❯ draft implementation plan",
            &kimi_rule78,
            "   ▶ Ready to build with this plan?",
            "",
            "   1. Update activity/pi_kimi.rs",
            "   2. Add activity/pi_kimi_tests.rs",
            "",
            "   ▶ 1. Approve and build",
            "     2. Revise plan",
            "",
            "   ↑/↓ select · 1/2 choose · ↵ confirm",
            &kimi_rule78,
        ],
    );
    kimi_pty.send(&kimi_plan_approval);
    assert_eq!(kimi_pty.status("kimi"), Some(Blocked));
    assert_eq!(kimi_pty.status("pi"), None);

    // Turn 1 settles to Idle: residual approval box lines, "Working" prose, and moon emoji in prose above editor.
    let kimi_turn1_done = render_lines(
        false,
        80,
        &[
            &kimi_rule78,
            "   ▶ Ready to build with this plan?",
            "   ▶ 1. Approve and build",
            "   ↑/↓ select · 1/2 choose · ↵ confirm",
            &kimi_rule78,
            " ● Working notes: Working status and 🌑 new moon symbol explained.",
            "",
            "  Worked for 7s · done 4:50 PM",
            &ed_top80,
            &ed_mid80,
            &ed_bot80,
            " auto  kimi-k2.5 thinking  ~/worker/code/shiju",
            "                                                   context: 12% (24k/200k)",
        ],
    );
    kimi_pty.send(&kimi_turn1_done);
    assert_eq!(kimi_pty.status("kimi"), Some(Idle));

    // Turn 2 under narrow resize (30 cols): bare moon spinner -> QuestionDialogComponent -> Idle.
    kimi_pty.resize(NARROW_SIZE);
    let [ed_top30, ed_mid30, ed_bot30] = kimi_editor_box("", 26);
    let kimi_rule28 = format!(" {}", rule('─', 28));
    let kimi_turn2_narrow_working = render_lines(
        false,
        30,
        &[
            " ❯ choose target",
            "",
            "  🌗",
            &ed_top30,
            &ed_mid30,
            &ed_bot30,
            " auto  kimi-k2.5",
            "              context: 15%",
        ],
    );
    kimi_pty.send(&kimi_turn2_narrow_working);
    assert_eq!(kimi_pty.status("kimi"), Some(Working));

    let kimi_turn2_narrow_question = render_lines(
        false,
        30,
        &[
            &kimi_rule28,
            "  question",
            "",
            "  Q1   Submit",
            "  ? Target platform?",
            "",
            "   → [1] macOS ARM",
            "     [2] Universal",
            "",
            "   ↑↓ select  1-3 / ↵ choos…",
            &kimi_rule28,
        ],
    );
    kimi_pty.send(&kimi_turn2_narrow_question);
    assert_eq!(kimi_pty.status("kimi"), Some(Blocked));

    let kimi_turn2_settled = render_lines(
        false,
        30,
        &[
            " ● Cancelled question.",
            &ed_top30,
            &ed_mid30,
            &ed_bot30,
            " auto  kimi-k2.5",
            "              context: 15%",
        ],
    );
    kimi_pty.send(&kimi_turn2_settled);
    assert_eq!(kimi_pty.status("kimi"), Some(Idle));
}

#[test]
fn cli_workbench_activity_pi_and_kimi_protocol_redraw_and_isolation() {
    use ProgramStatus::{Blocked, Idle, Working};

    let t0 = Instant::now();

    // 1. Native OSC 7501 protocol path for Pi (app=pi) and Kimi Code (app=kimi-code),
    //    including subagent child record filtering and cross-app isolation without screen allocation.
    let mut osc_h = TrackerHarness::new(DEFAULT_SIZE);
    osc_h.feed("\x1b]7501;state=working:app=pi:msg=c2Vzc2lvbg==\x1b\\");
    assert_eq!(osc_h.status_at("pi", t0), Some(Working));
    assert_eq!(osc_h.status_at("kimi", t0), None);
    assert!(!osc_h.tracker.has_screen_parser());

    osc_h.feed("\x1b]7501;state=blocked:app=pi:kind=permission\x1b\\");
    assert_eq!(osc_h.status_at("pi", t0 + Duration::from_millis(20)), Some(Blocked));

    osc_h.feed("\x1b]7501;state=done:app=pi\x1b\\");
    assert_eq!(osc_h.status_at("pi", t0 + Duration::from_millis(40)), Some(Idle));

    // Kimi Code root reports app=kimi-code and child reports carry id=agent-...
    osc_h.feed(
        "\x1b]7501;state=working:app=kimi-code\x1b\\\
         \x1b]7501;state=blocked:id=agent-123456:title=subagent\x1b\\",
    );
    assert_eq!(osc_h.status_at("kimi", t0 + Duration::from_millis(60)), Some(Working));
    assert_eq!(osc_h.status_at("pi", t0 + Duration::from_millis(60)), Some(Idle));

    osc_h.feed("\x1b]7501;state=blocked:app=kimi-code:kind=question\x1b\\");
    assert_eq!(osc_h.status_at("kimi", t0 + Duration::from_millis(80)), Some(Blocked));

    osc_h.feed("\x1b]7501;state=error:app=kimi-code\x1b\\");
    assert_eq!(osc_h.status_at("kimi", t0 + Duration::from_millis(100)), Some(Idle));

    // Per-app clear on app=kimi-code must immediately settle strong Working without a 700ms hold.
    osc_h.feed("\x1b]7501;state=working:app=kimi-code\x1b\\");
    assert_eq!(osc_h.status_at("kimi", t0 + Duration::from_millis(105)), Some(Working));
    osc_h.feed("\x1b]7501;state=clear:app=kimi-code\x1b\\");
    assert_eq!(osc_h.status_at("kimi", t0 + Duration::from_millis(110)), None);
    assert_eq!(osc_h.status_at("pi", t0 + Duration::from_millis(110)), Some(Idle));

    // Global clear on TUI exit clears both without building screen parser.
    osc_h.feed("\x1b]7501;state=clear\x1b\\");
    assert_eq!(osc_h.status_at("pi", t0 + Duration::from_millis(120)), None);
    assert_eq!(osc_h.status_at("kimi", t0 + Duration::from_millis(120)), None);
    assert!(!osc_h.tracker.has_screen_parser());

    // 2. Transient blank redraw on Pi alternate screen holds Working for <700ms and settles immediately on Idle.
    let mut redraw_h = TrackerHarness::new(DEFAULT_SIZE);
    let border80 = rule('─', 80);
    redraw_h.feed(&render_lines(
        true,
        80,
        &[
            &pi_working_border('⠙', "Working (escape to interrupt)", 80),
            " ",
            &border80,
            "~/repo",
            "0.5%/200k (auto)                                              claude-sonnet-4-5",
        ],
    ));
    assert_eq!(redraw_h.status_at("pi", t0), Some(Working));
    redraw_h.feed("\x1b[2J\x1b[H");
    assert_eq!(redraw_h.status_at("pi", t0 + Duration::from_millis(150)), Some(Working));
    assert_eq!(redraw_h.status_at("kimi", t0 + Duration::from_millis(150)), None);
    redraw_h.feed(&render_lines(
        true,
        80,
        &[
            &border80,
            " Working word typed inside editor input must stay Idle",
            &border80,
            "~/repo",
            "0.8%/200k (auto)                                              claude-sonnet-4-5",
        ],
    ));
    assert_eq!(redraw_h.status_at("pi", t0 + Duration::from_millis(200)), Some(Idle));

    // 3. Standalone Pi StatusIndicator (non-embedded custom editor) & Kimi TrustPrompt / ApiKey dialog.
    let mut extra_h = TrackerHarness::new(DEFAULT_SIZE);
    extra_h.feed(&render_lines(
        false,
        80,
        &[
            " ⠋ Compacting context... (escape to cancel)",
            "",
            &border80,
            " ",
            &border80,
            "~/repo",
            "82.0%/200k (auto)                                             claude-sonnet-4-5",
        ],
    ));
    assert_eq!(extra_h.status_at("pi", t0 + Duration::from_secs(2)), Some(Working));

    let kimi_rule78 = format!(" {}", rule('─', 78));
    extra_h.feed(&render_lines(
        false,
        80,
        &[
            &kimi_rule78,
            "  Trust this folder?",
            "  ↑↓ navigate · Enter select · Esc exit",
            "",
            "  /Users/demo/project",
            "",
            "   ❯ Trust and continue",
            "     Exit",
            &kimi_rule78,
        ],
    ));
    assert_eq!(extra_h.status_at("kimi", t0 + Duration::from_secs(3)), Some(Blocked));
    assert_eq!(extra_h.status_at("pi", t0 + Duration::from_secs(3)), None);

    // 4. Kimi ApiKeyInputDialogComponent (rounded box with input + submit/cancel footer) and
    //    Pi ExtensionInputComponent under active OSC 9;4;3 progress must still prioritize Blocked.
    extra_h.feed(&format!(
        "\x1b]9;4;3\x07{}",
        render_lines(
            false,
            80,
            &[
                &format!(" ╭{}╮", rule('─', 76)),
                &format!(" │  Enter API key for Moonshot{}│", " ".repeat(48)),
                &format!(" │{}│", " ".repeat(76)),
                &format!(" │  > ••••••••{}│", " ".repeat(64)),
                &format!(" │{}│", " ".repeat(76)),
                &format!(" │  Enter to submit  ·  Esc to cancel{}│", " ".repeat(41)),
                &format!(" ╰{}╯", rule('─', 76)),
            ],
        )
    ));
    assert_eq!(extra_h.status_at("kimi", t0 + Duration::from_secs(4)), Some(Blocked));

    extra_h.feed(&render_lines(
        true,
        80,
        &[
            &border80,
            "",
            " Enter target branch name",
            "",
            " > feature/pty-status",
            "",
            " enter submit  escape/ctrl+c cancel",
            "",
            &border80,
            "~/repo",
            "4.0%/200k (auto)                                              claude-sonnet-4-5",
        ],
    ));
    assert_eq!(extra_h.status_at("pi", t0 + Duration::from_secs(5)), Some(Blocked));
    extra_h.feed("\x1b]9;4;0\x07");
}
