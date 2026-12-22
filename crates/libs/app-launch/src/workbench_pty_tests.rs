use crate::{
    host,
    request::LaunchMaterial,
    workbench_pty::{PtyAttachment, PtyOutput, PtySize, REPLAY_CAPACITY, WorkbenchPty},
};
use std::{
    io,
    os::unix::process::ExitStatusExt,
    process::Command,
    time::{Duration, Instant},
};

const SIZE: PtySize = PtySize { rows: 24, cols: 80 };
const DEADLINE: Duration = Duration::from_secs(5);

fn shell(root: &tempfile::TempDir, script: &str) -> Command {
    let cwd = root.path().canonicalize().unwrap();
    host::command(
        LaunchMaterial {
            program: "/bin/sh".into(),
            cwd: cwd.clone(),
            args: vec!["-c".into(), script.into()],
            skip_permissions: false,
        },
        &cwd,
        &[],
    )
    .unwrap()
}

fn read_until(session: &WorkbenchPty, attachment: &mut PtyAttachment, needle: &[u8]) -> Vec<u8> {
    let deadline = Instant::now() + DEADLINE;
    let mut bytes = Vec::new();
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        assert!(!remaining.is_zero(), "timed out waiting for {needle:?}; got {bytes:?}");
        let output = session.read(attachment, remaining).unwrap();
        assert!(!output.truncated);
        bytes.extend(output.bytes);
        if bytes.windows(needle.len()).any(|window| window == needle) {
            return bytes;
        }
        assert!(!output.finished, "exited before {needle:?}; got {bytes:?}");
    }
}

fn read_exit(session: &WorkbenchPty, attachment: &mut PtyAttachment) -> PtyOutput {
    let deadline = Instant::now() + DEADLINE;
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        assert!(!remaining.is_zero(), "PTY did not exit");
        let output = session.read(attachment, remaining).unwrap();
        if output.finished {
            return output;
        }
    }
}

fn assert_clean(root: &tempfile::TempDir, pid: u32) {
    assert_eq!(unsafe { libc::kill(pid as libc::pid_t, 0) }, -1);
    assert_eq!(io::Error::last_os_error().raw_os_error(), Some(libc::ESRCH));
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
}

#[test]
fn cli_workbench_pty_same_process_survives_reattachment() {
    let root = tempfile::tempdir().unwrap();
    let script = r#"
        test -t 0 && test -t 1 && test -t 2 && test -d "$TMPDIR" || exit 9
        printf 'pid:%s\n' "$$"
        stty size
        printf 'ready\n'
        IFS= read -r value || exit 10
        printf 'received:%s\n' "$value"
        stty size
        printf 'same:%s\n' "$$"
        exit 7
    "#;
    let pty = WorkbenchPty::spawn(shell(&root, script), root.path(), SIZE).unwrap();
    let pid = pty.pid();
    let mut first = pty.attach(0).unwrap();
    let start = read_until(&pty, &mut first, b"ready\r\n");
    assert_eq!(start, format!("pid:{pid}\r\n24 80\r\nready\r\n").as_bytes());
    let cursor = first.cursor();
    first.detach();
    assert_eq!(pty.exit_status().unwrap(), None);

    let mut second = pty.attach(cursor).unwrap();
    pty.resize(&second, PtySize { rows: 35, cols: 91 }).unwrap();
    assert_eq!(pty.write(&second, b"hello\n").unwrap(), 6);
    let end = read_until(&pty, &mut second, format!("same:{pid}\r\n").as_bytes());
    assert_eq!(end, format!("hello\r\nreceived:hello\r\n35 91\r\nsame:{pid}\r\n").as_bytes());
    assert!(read_exit(&pty, &mut second).bytes.is_empty());
    let status = pty.exit_status().unwrap().unwrap();
    assert_eq!(status.code(), Some(7));
    assert_eq!(pty.stop().unwrap(), status);
    assert_eq!(pty.write(&second, b"x").unwrap_err().kind(), io::ErrorKind::BrokenPipe);
    assert_eq!(pty.resize(&second, SIZE).unwrap_err().kind(), io::ErrorKind::BrokenPipe);
    assert_clean(&root, pid);
    eprintln!(
        "PTY shell PID {pid} before and after reattach, exit 7, PID reaped and tempdir removed"
    );
}

#[test]
fn cli_workbench_pty_replays_bounded_tail_after_exit() {
    let root = tempfile::tempdir().unwrap();
    let script = format!("head -c {} /dev/zero | tr '\\000' x; printf 'tail'", REPLAY_CAPACITY * 2);
    let pty = WorkbenchPty::spawn(shell(&root, &script), root.path(), SIZE).unwrap();
    let deadline = Instant::now() + DEADLINE;
    while pty.exit_status().unwrap().is_none() {
        assert!(Instant::now() < deadline, "detached PTY did not exit");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(pty.exit_status().unwrap().unwrap().success());

    let mut replay = pty.attach(0).unwrap();
    let output = pty.read(&mut replay, Duration::ZERO).unwrap();
    assert!(output.finished && output.truncated);
    assert_eq!(output.start, (REPLAY_CAPACITY + 4) as u64);
    assert_eq!(output.next, (REPLAY_CAPACITY * 2 + 4) as u64);
    assert_eq!(output.bytes.len(), REPLAY_CAPACITY);
    assert!(output.bytes[..REPLAY_CAPACITY - 4].iter().all(|byte| *byte == b'x'));
    assert_eq!(&output.bytes[REPLAY_CAPACITY - 4..], b"tail");
    assert!(pty.read(&mut replay, Duration::ZERO).unwrap().bytes.is_empty());
    let mut resumed = pty.attach(output.next - 4).unwrap();
    let tail = pty.read(&mut resumed, Duration::ZERO).unwrap();
    assert!(!tail.truncated);
    assert_eq!(tail.bytes, b"tail");
    assert!(pty.attach(output.next + 1).is_err());
    assert_clean(&root, pty.pid());
}

#[test]
fn cli_workbench_pty_stop_and_drop_clean_only_owned_sessions() {
    let root = tempfile::tempdir().unwrap();
    let start = || {
        WorkbenchPty::spawn(shell(&root, "printf ready; read value"), root.path(), SIZE).unwrap()
    };
    let first = start();
    let second = start();
    let mut attachment = first.attach(0).unwrap();
    let mut other = second.attach(0).unwrap();
    read_until(&first, &mut attachment, b"ready");
    read_until(&second, &mut other, b"ready");
    assert_eq!(
        second.read(&mut attachment, Duration::ZERO).unwrap_err().kind(),
        io::ErrorKind::InvalidInput
    );
    assert_eq!(second.write(&attachment, b"x").unwrap_err().kind(), io::ErrorKind::InvalidInput);
    assert_eq!(second.resize(&attachment, SIZE).unwrap_err().kind(), io::ErrorKind::InvalidInput);
    let status = first.stop().unwrap();
    assert!(matches!(status.signal(), Some(libc::SIGHUP | libc::SIGTERM | libc::SIGKILL)));
    assert_eq!(first.stop().unwrap(), status);
    drop(other);
    assert_eq!(second.exit_status().unwrap(), None);
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 1);
    let second_pid = second.pid();
    drop(second);
    assert_clean(&root, second_pid);
    assert_clean(&root, first.pid());
}

#[test]
fn cli_workbench_pty_stop_escalates_and_terminates_detached_session_descendants() {
    let root = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let script = r#"
        trap '' HUP TERM
        python3 -c '
import os, signal, time
os.setpgrp()
signal.signal(signal.SIGHUP, signal.SIG_IGN)
print("child:" + str(os.getpid()), flush=True)
time.sleep(60)
' &
        wait
    "#;
    let pty = WorkbenchPty::spawn(shell(&home, script), root.path(), SIZE).unwrap();
    let mut reader = pty.attach(0).unwrap();
    let output = String::from_utf8(read_until(&pty, &mut reader, b"\r\n")).unwrap();
    let child_pid: u32 = output.trim().strip_prefix("child:").unwrap().parse().unwrap();
    assert_eq!(unsafe { libc::kill(child_pid as libc::pid_t, 0) }, 0);

    let status = pty.stop().unwrap();
    assert_eq!(status.signal(), Some(libc::SIGKILL));
    assert_eq!(unsafe { libc::kill(child_pid as libc::pid_t, 0) }, -1);
    assert_eq!(io::Error::last_os_error().raw_os_error(), Some(libc::ESRCH));
    assert_clean(&root, pty.pid());
}

#[test]
fn cli_workbench_pty_failed_spawn_removes_private_directory() {
    let root = tempfile::tempdir().unwrap();
    let mut command = Command::new(root.path().join("missing-executable"));
    command.current_dir(root.path());
    let error = WorkbenchPty::spawn(command, root.path(), SIZE).err().unwrap();
    assert_eq!(error.kind(), io::ErrorKind::NotFound);
    assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 0);
}

#[test]
fn cli_workbench_pty_tracks_latest_title_without_consuming_output() {
    let root = tempfile::tempdir().unwrap();
    let script = r#"
        printf '\033]2;working\007'
        read -r line
        printf '\033]52;ignored\007'
        printf '\033]0;idle\033\\'
        printf 'updated'
    "#;
    let process = WorkbenchPty::spawn(shell(&root, script), root.path(), SIZE).unwrap();
    let mut reader = process.attach(0).unwrap();

    read_until(&process, &mut reader, b"working\x07");
    assert_eq!(process.terminal_title().as_deref(), Some("working"));
    process.write(&reader, b"continue\n").unwrap();
    read_until(&process, &mut reader, b"updated");
    assert_eq!(process.terminal_title().as_deref(), Some("idle"));
}

#[test]
fn cli_workbench_pty_tracks_opencode_root_status_across_reads() {
    use crate::workbench_pty::ProgramStatus::{Blocked, Idle, Working};

    let root = tempfile::tempdir().unwrap();
    let script = r#"
        stty -echo
        printf '\033]7501;?\033\\\033]75'
        read -r line
        printf '01;state=working:app=opencode:title=VGFzaw==\033'
        read -r line
        printf '\\'
        read -r line
        printf '\033]2;OC | Task\007'
        printf '\033]7501;state=blocked:kind=question:app=opencode\007'
        printf '\033]7501;state=working:id=ses_b:app=opencode\007'
        printf '\033]7501;state=clear:id=ses_b\007waiting'
        read -r line
        printf '\033]7501;state=idle:app=opencode\033\\ready'
        read -r line
        printf '\033]7501;state=clear\007cleared'
    "#;
    let process = WorkbenchPty::spawn(shell(&root, script), root.path(), SIZE).unwrap();
    let mut reader = process.attach(0).unwrap();
    read_until(&process, &mut reader, b"\x1b]7501;?\x1b\\\x1b]75");
    assert_eq!(process.opencode_status(), None);

    for (marker, expected) in [
        (b"VGFzaw==\x1b".as_slice(), None),
        (b"\\", Some(Working)),
        (b"waiting", Some(Blocked)),
        (b"ready", Some(Idle)),
        (b"cleared", None),
    ] {
        assert_eq!(process.write(&reader, b"\n").unwrap(), 1);
        read_until(&process, &mut reader, marker);
        assert_eq!(process.opencode_status(), expected);
    }
    assert_eq!(process.terminal_title().as_deref(), Some("OC | Task"));
}

#[test]
fn cli_workbench_opencode_follows_the_live_footer_until_native_status_arrives() {
    use crate::workbench_pty::ProgramStatus::{Blocked, Idle, Working};

    let root = tempfile::tempdir().unwrap();
    let script = r#"
        stty -echo
        printf '\033[?1049h\033[2J\033[19;1Hesc to interrupt\033[20;1H┃\033[21;1H┃ Build  Model\033[22;1H┃\033[23;1H╹▀▀▀▀▀▀\033[24;1H~/project  shift+tab agents  ctrl+p commands'
        read -r line
        printf '\033[30;1H\033[2Kesc \033[34mto interrupt\033[0m'
        read -r line
        printf '\r\033[2K↑↓ select   enter submit   esc dismiss'
        read -r line
        printf '\r\033[2K■■⬝⬝'
        read -r line
        printf '\033[28;1H\033[J┃ △ Permission required'
        read -r line
        printf '\033[26;1H\033[J┃\033[27;1H┃ Build  Model\033[28;1H┃\033[29;1H╹▀▀▀▀▀▀\033[30;1H~/ready  shift+tab agents  ctrl+p commands'
        read -r line
        printf '\r\033[2KOpenCode  esc again to interrupt'
        read -r line
        printf '\033]7501;state=idle:app=opencode\007'
        printf '\033]7501;state=working:app=other\007'
        read -r line
        printf '\033]7501;state=clear\007'
    "#;
    let process = WorkbenchPty::spawn(shell(&root, script), root.path(), SIZE).unwrap();
    let mut reader = process.attach(0).unwrap();
    read_until(&process, &mut reader, b"ctrl+p commands");
    assert_eq!(process.opencode_status(), Some(Idle));
    process.resize(&reader, PtySize { rows: 30, cols: 90 }).unwrap();
    for (marker, expected) in [
        ("interrupt\x1b[0m", Some(Working)),
        ("esc dismiss", Some(Blocked)),
        ("■■⬝⬝", Some(Working)),
        ("Permission required", Some(Blocked)),
        ("~/ready  shift+tab agents  ctrl+p commands", Some(Idle)),
        ("again to interrupt", Some(Working)),
        ("app=other\x07", Some(Idle)),
        ("state=clear\x07", None),
    ] {
        assert_eq!(process.write(&reader, b"\n").unwrap(), 1);
        read_until(&process, &mut reader, marker.as_bytes());
        assert_eq!(process.opencode_status(), expected, "after {marker}");
    }
}

#[test]
fn cli_workbench_pty_tracks_antigravity_root_status_across_reads() {
    use crate::workbench_pty::ProgramStatus::{Blocked, Idle, Working};

    let root = tempfile::tempdir().unwrap();
    let script = r#"
        stty -echo
        printf '\033]7501;?\007ready-probe'
        read -r line
        printf '\033]7501;state=idle:app=antigravity\007idle-state'
        read -r line
        printf '\033]7501;state=working:app=antigravity:title=VGFzaw==\007'
        printf '\033]7501;state=blocked:id=sub_1:app=antigravity\007'
        printf '\033]7501;state=clear:id=sub_1\007working-state'
        read -r line
        printf '\033]7501;state=blocked:kind=permission:app=antigravity\007blocked-state'
        read -r line
        printf '\033]7501;state=done:app=antigravity:msg=VGFzayBjb21wbGV0ZQ==\007done-state'
        read -r line
        printf '\033]7501;state=error:app=antigravity\007'
        printf '\033]7501;state=working:app=opencode\007error-state'
        read -r line
        printf '\033]7501;state=clear\007cleared-state'
    "#;
    let process = WorkbenchPty::spawn(shell(&root, script), root.path(), SIZE).unwrap();
    let mut reader = process.attach(0).unwrap();
    read_until(&process, &mut reader, b"ready-probe");
    assert_eq!(process.antigravity_status(), None);

    for (marker, expected) in [
        (b"idle-state".as_slice(), Some(Idle)),
        (b"working-state", Some(Working)),
        (b"blocked-state", Some(Blocked)),
        (b"done-state", Some(Idle)),
        (b"error-state", Some(Idle)),
        (b"cleared-state", None),
    ] {
        assert_eq!(process.write(&reader, b"\n").unwrap(), 1);
        read_until(&process, &mut reader, marker);
        assert_eq!(process.antigravity_status(), expected);
    }
}

#[test]
fn cli_workbench_pty_tracks_terminal_title_across_split_osc_sequences() {
    let root = tempfile::tempdir().unwrap();
    let script = r#"
        stty -echo
        printf '\033]2;split'
        read -r line
        printf ' title\007step1'
        read -r line
        printf '\033]0;second'
        read -r line
        printf ' title\033'
        read -r line
        printf '\\step2'
    "#;
    let process = WorkbenchPty::spawn(shell(&root, script), root.path(), SIZE).unwrap();
    let mut reader = process.attach(0).unwrap();

    read_until(&process, &mut reader, b"split");
    assert_eq!(process.terminal_title(), None);

    process.write(&reader, b"\n").unwrap();
    read_until(&process, &mut reader, b"step1");
    assert_eq!(process.terminal_title().as_deref(), Some("split title"));

    process.write(&reader, b"\n").unwrap();
    read_until(&process, &mut reader, b"second");
    assert_eq!(process.terminal_title().as_deref(), Some("split title"));

    process.write(&reader, b"\n").unwrap();
    read_until(&process, &mut reader, b" title\x1b");
    assert_eq!(process.terminal_title().as_deref(), Some("split title"));

    process.write(&reader, b"\n").unwrap();
    read_until(&process, &mut reader, b"step2");
    assert_eq!(process.terminal_title().as_deref(), Some("second title"));
}

#[test]
fn cli_workbench_pty_tracks_activity_without_changing_either_cursor() {
    use crate::workbench_pty::ProgramStatus::Working;

    let root = tempfile::tempdir().unwrap();
    let command = shell(&root, r"printf '\033]2;project\007\033[2J\033[24;1Hesc to interrupt'");
    let process = WorkbenchPty::spawn(command, root.path(), SIZE).unwrap();
    let mut first = process.attach(0).unwrap();
    let mut second = process.attach(0).unwrap();
    let expected = b"\x1b]2;project\x07\x1b[2J\x1b[24;1Hesc to interrupt";
    assert_eq!(read_until(&process, &mut first, b"interrupt"), expected.as_slice());
    assert_eq!(process.terminal_title().as_deref(), Some("project"));
    assert_eq!(process.program_status("shell"), None);
    assert_eq!(process.opencode_status(), Some(Working));
    assert_eq!(process.program_status("opencode"), Some(Working));
    assert_eq!(second.cursor(), 0);
    assert_eq!(read_until(&process, &mut second, b"interrupt"), expected.as_slice());
    assert_eq!(first.cursor(), expected.len() as u64);
    assert_eq!(second.cursor(), first.cursor());
}
