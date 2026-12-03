use super::isolated_stdio::{
    spawn_isolated_stdio, spawn_isolated_stdio_with_scratch, spawn_isolated_stdio_with_session_pipe,
};
use crate::filesystem::{FileSystemHandlers, FileSystemHandlersOptions};
use acp_types::types::PermissionMode;
use agent_client_protocol::ReadTextFileRequest;
use std::ffi::OsString;
use std::fs;
use std::io::{self, BufRead, Write};
use std::net::{Ipv4Addr, TcpStream};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::time::timeout;
use windows_sys::Win32::Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_DUP_HANDLE, WaitForSingleObject};

const DEADLINE: Duration = Duration::from_secs(15);
const READ_FIXTURE: &str = "isolated_stdio_tests::read_fixture";
const PARK_FIXTURE: &str = "isolated_stdio_tests::park_fixture";
const SCRATCH_FIXTURE: &str = "isolated_stdio_tests::scratch_fixture";
const SESSION_PIPE_FIXTURE: &str = "isolated_stdio_tests::session_pipe_fixture";
const EXIT_HOST: &str = "isolated_stdio_tests::exit_host_fixture";
const MARKER: &str = "workspace marker";
const MODEL_REQUEST: &[u8] = b"GET /fixture HTTP/1.0\r\n\r\n";
const MODEL_RESPONSE: &[u8] = b"HTTP/1.0 200 OK\r\nContent-Length: 2\r\n\r\nOK";
const HOST_PROCESS_SYNCHRONIZE: u32 = 0x0010_0000;

fn exact(test: &str) -> [OsString; 4] {
    ["--exact", test, "--ignored", "--nocapture"].map(OsString::from)
}

fn start(test: &str, extra: &[&str]) -> super::isolated_stdio::IsolatedStdio {
    let mut args = exact(test).to_vec();
    args.extend(extra.iter().copied().map(OsString::from));
    spawn_isolated_stdio(&std::env::current_exe().unwrap(), &args).unwrap()
}

fn line(input: &mut impl BufRead) -> String {
    let mut text = String::new();
    assert_ne!(input.read_line(&mut text).unwrap(), 0);
    text.trim_end_matches(['\r', '\n']).into()
}

#[test]
#[ignore = "launched as the Windows LPAC fixture"]
fn read_fixture() {
    let mut input = io::stdin().lock();
    let outside = PathBuf::from(line(&mut input));
    let workspace = PathBuf::from(line(&mut input));
    let port: u16 = line(&mut input).parse().unwrap();
    let host_pid: u32 = line(&mut input).parse().unwrap();
    let sibling_pid: u32 = line(&mut input).parse().unwrap();
    assert!(std::env::var_os("PATH").is_none());
    assert!(std::env::var_os("USERPROFILE").is_none());
    assert_eq!(std::env::args().last().as_deref(), Some("带引号 \" \\"));
    assert_eq!(std::env::args().nth_back(1).as_deref(), Some(""));
    for path in [outside, workspace] {
        let error = fs::read(&path).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(
            fs::OpenOptions::new().write(true).open(path).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
    }
    for pid in [host_pid, sibling_pid] {
        assert!(unsafe { OpenProcess(PROCESS_DUP_HANDLE, 0, pid) }.is_null());
    }
    let shell = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32/cmd.exe");
    assert!(std::process::Command::new(shell).args(["/d", "/c", "exit 0"]).spawn().is_err());
    let error =
        TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, port).into(), DEADLINE).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
    println!("fs/read_text_file fixture.txt");
    io::stdout().flush().unwrap();
    assert_eq!(line(&mut input), MARKER);
    println!("model/fixture");
    io::stdout().flush().unwrap();
    assert_eq!(line(&mut input), "OK");
    println!("fixture-consumed");
}

#[test]
#[ignore = "launched as the Windows LPAC lifecycle fixture"]
fn park_fixture() {
    println!("fixture-ready");
    io::stdout().flush().unwrap();
    loop {
        std::thread::park();
    }
}

#[test]
#[ignore = "launched as the Windows LPAC scratch fixture"]
fn scratch_fixture() {
    let workspace = std::env::current_dir().unwrap();
    assert_eq!(workspace.file_name().unwrap(), "Workspace");
    assert!(std::env::var_os("PATH").is_none());
    fs::write("marker", b"scratch data").unwrap();
    println!("workspace:{}", workspace.display());
    io::stdout().flush().unwrap();
    let sibling = PathBuf::from(line(&mut io::stdin().lock()));
    assert_eq!(fs::read(sibling.join("marker")).unwrap_err().kind(), io::ErrorKind::PermissionDenied);
    assert_eq!(fs::read("marker").unwrap(), b"scratch data");
    println!("scratch-isolated");
}

#[test]
#[ignore = "launched as the Windows LPAC duplex fixture"]
fn session_pipe_fixture() {
    let handle: usize = std::env::var("SHIJU_ACP_SESSION_PIPE").unwrap().parse().unwrap();
    let mut pipe = io::BufReader::new(unsafe { fs::File::from_raw_handle(handle as _) });
    println!("acp-ready");
    io::stdout().flush().unwrap();
    pipe.get_mut().write_all(b"model-request\n").unwrap();
    assert_eq!(line(&mut pipe), "model-reply");
    assert_eq!(line(&mut io::stdin().lock()), "acp-request");
    println!("acp-done");
}

#[tokio::test]
async fn windows_acp_isolated_session_pipe_keeps_model_traffic_off_stdio() {
    let mut child = spawn_isolated_stdio_with_session_pipe(
        &std::env::current_exe().unwrap(), &exact(SESSION_PIPE_FIXTURE),
    ).unwrap();
    let mut stdin = child.take_stdin().unwrap();
    let mut stdout = BufReader::new(child.take_stdout().unwrap());
    let mut pipe = BufReader::new(child.take_session_pipe().unwrap());
    wait_for_line(&mut stdout, "acp-ready").await;
    wait_for_line(&mut pipe, "model-request").await;
    pipe.get_mut().write_all(b"model-reply\n").await.unwrap();
    stdin.write_all(b"acp-request\n").await.unwrap();
    wait_for_line(&mut stdout, "acp-done").await;
    drop((stdin, pipe));
    assert!(timeout(DEADLINE, child.wait()).await.unwrap().unwrap().success());
}

#[tokio::test]
async fn windows_acp_isolated_scratch_is_request_local_and_reclaimed() {
    let executable = std::env::current_exe().unwrap();
    let mut first = spawn_isolated_stdio_with_scratch(&executable, &exact(SCRATCH_FIXTURE)).unwrap();
    let mut second = spawn_isolated_stdio_with_scratch(&executable, &exact(SCRATCH_FIXTURE)).unwrap();
    let mut first_stdout = BufReader::new(first.take_stdout().unwrap());
    let mut second_stdout = BufReader::new(second.take_stdout().unwrap());
    let first_path = wait_for_line(&mut first_stdout, "workspace:").await;
    let second_path = wait_for_line(&mut second_stdout, "workspace:").await;
    let first_path = PathBuf::from(first_path.strip_prefix("workspace:").unwrap());
    let second_path = PathBuf::from(second_path.strip_prefix("workspace:").unwrap());
    assert_ne!(first_path, second_path);
    let mut first_stdin = first.take_stdin().unwrap();
    let mut second_stdin = second.take_stdin().unwrap();
    first_stdin.write_all(format!("{}\n", second_path.display()).as_bytes()).await.unwrap();
    second_stdin.write_all(format!("{}\n", first_path.display()).as_bytes()).await.unwrap();
    tokio::join!(
        wait_for_line(&mut first_stdout, "scratch-isolated"),
        wait_for_line(&mut second_stdout, "scratch-isolated"),
    );
    drop((first_stdin, second_stdin));
    assert!(timeout(DEADLINE, first.wait()).await.unwrap().unwrap().success());
    assert!(timeout(DEADLINE, second.wait()).await.unwrap().unwrap().success());
    assert!(!first_path.exists());
    assert!(!second_path.exists());
}

#[tokio::test]
async fn windows_acp_isolated_scratch_cancel_closes_protocol_and_removes_workspace() {
    let mut child = spawn_isolated_stdio_with_scratch(
        &std::env::current_exe().unwrap(), &exact(SCRATCH_FIXTURE),
    ).unwrap();
    let _stdin = child.take_stdin().unwrap();
    let mut stdout = BufReader::new(child.take_stdout().unwrap());
    let path = wait_for_line(&mut stdout, "workspace:").await;
    let path = PathBuf::from(path.strip_prefix("workspace:").unwrap());
    timeout(DEADLINE, child.cancel()).await.unwrap().unwrap();
    expect_pipe_close(stdout).await;
    assert!(!path.exists());
}

#[test]
#[ignore = "launches the LPAC fixture and exits without destructors"]
fn exit_host_fixture() {
    tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async {
        let mut child = start(PARK_FIXTURE, &[]);
        let mut stdout = BufReader::new(child.take_stdout().unwrap());
        wait_for_line(&mut stdout, "fixture-ready").await;
        println!("fixture-pid:{}", child.process_id());
        io::stdout().flush().unwrap();
        assert_eq!(line(&mut io::stdin().lock()), "exit");
        std::process::exit(0);
    });
}

async fn wait_for_line(
    output: &mut (impl tokio::io::AsyncBufRead + Unpin),
    expected: &str,
) -> String {
    timeout(DEADLINE, async {
        let mut text = String::new();
        loop {
            text.clear();
            assert_ne!(output.read_line(&mut text).await.unwrap(), 0, "missing {expected}");
            let text = text.trim_end_matches(['\r', '\n']);
            if text.starts_with(expected) {
                return text.to_owned();
            }
        }
    })
    .await
    .expect("Windows isolated process did not respond")
}

#[tokio::test]
async fn windows_acp_isolated_only_reads_through_the_host_protocol() {
    let dir = tempfile::Builder::new().prefix("ACP 私有 ").tempdir().unwrap();
    let workspace = dir.path().join("workspace");
    fs::create_dir(&workspace).unwrap();
    let fixture = workspace.join("fixture.txt");
    let outside = dir.path().join("outside.txt");
    fs::write(&fixture, MARKER).unwrap();
    fs::write(&outside, "outside marker").unwrap();
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let model_address = listener.local_addr().unwrap();

    let mut other_session = start(PARK_FIXTURE, &[]);
    let mut other_stdout = BufReader::new(other_session.take_stdout().unwrap());
    wait_for_line(&mut other_stdout, "fixture-ready").await;
    let mut child = start(READ_FIXTURE, &["", "带引号 \" \\"]);
    let mut stdout = BufReader::new(child.take_stdout().unwrap());
    let mut stderr = child.take_stderr().unwrap();
    let diagnostics = tokio::spawn(async move {
        let mut text = String::new();
        let _ = stderr.read_to_string(&mut text).await;
        text
    });
    let mut stdin = child.take_stdin().unwrap();
    let inputs = format!(
        "{}\n{}\n{}\n{}\n{}\n",
        outside.display(),
        fixture.display(),
        model_address.port(),
        std::process::id(),
        other_session.process_id(),
    );
    timeout(DEADLINE, async {
        stdin.write_all(inputs.as_bytes()).await.unwrap();
        let request = wait_for_line(&mut stdout, "fs/read_text_file ").await;
        let path = request.strip_prefix("fs/read_text_file ").unwrap();
        let handlers = FileSystemHandlers::new(FileSystemHandlersOptions {
            cwd: workspace.clone(),
            permission_mode: PermissionMode::ApproveReads,
            ..Default::default()
        });
        assert!(
            handlers.read_text_file(&ReadTextFileRequest::new("fixture", &outside)).await.is_err()
        );
        let contents = handlers
            .read_text_file(&ReadTextFileRequest::new("fixture", path))
            .await
            .unwrap()
            .content;
        stdin.write_all(format!("{contents}\n").as_bytes()).await.unwrap();
        let request = wait_for_line(&mut stdout, "model/fixture").await;
        assert_eq!(request, "model/fixture");
        let (_, response) = tokio::join!(
            async {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = [0u8; MODEL_REQUEST.len()];
                socket.read_exact(&mut request).await.unwrap();
                assert_eq!(request, MODEL_REQUEST);
                socket.write_all(MODEL_RESPONSE).await.unwrap();
            },
            async {
                let mut socket = tokio::net::TcpStream::connect(model_address).await.unwrap();
                socket.write_all(MODEL_REQUEST).await.unwrap();
                let mut response = Vec::new();
                socket.read_to_end(&mut response).await.unwrap();
                response
            },
        );
        assert_eq!(response, MODEL_RESPONSE);
        stdin.write_all(b"OK\n").await.unwrap();
        wait_for_line(&mut stdout, "fixture-consumed").await;
    })
    .await
    .unwrap();
    drop(stdin);
    let status = timeout(DEADLINE, child.wait()).await.unwrap().unwrap();
    let diagnostics = timeout(DEADLINE, diagnostics).await.unwrap().unwrap();
    assert!(status.success(), "{status}: {diagnostics}");
    assert!(timeout(Duration::from_millis(100), listener.accept()).await.is_err());
    assert_eq!(fs::read_to_string(outside).unwrap(), "outside marker");
    assert_eq!(fs::read_to_string(fixture).unwrap(), MARKER);
    timeout(DEADLINE, other_session.cancel()).await.unwrap().unwrap();
}

#[test]
fn windows_acp_isolated_rejects_path_search_and_unc() {
    for executable in ["cmd.exe", r"\\.\pipe\fixture.exe", r"\\server\share\fixture.exe"] {
        assert!(matches!(
            spawn_isolated_stdio(Path::new(executable), &[]),
            Err(error) if error.kind() == io::ErrorKind::InvalidInput
        ));
    }
}

fn open_for_wait(pid: u32) -> OwnedHandle {
    let handle = unsafe { OpenProcess(HOST_PROCESS_SYNCHRONIZE, 0, pid) };
    assert!(!handle.is_null(), "{}", io::Error::last_os_error());
    unsafe { OwnedHandle::from_raw_handle(handle) }
}

async fn expect_pipe_close(mut stdout: impl AsyncRead + Unpin) {
    let mut text = Vec::new();
    timeout(DEADLINE, stdout.read_to_end(&mut text)).await.unwrap().unwrap();
}

#[tokio::test]
async fn windows_acp_isolated_cancels_process_and_closes_ipc() {
    let mut child = start(PARK_FIXTURE, &[]);
    let mut stdout = BufReader::new(child.take_stdout().unwrap());
    wait_for_line(&mut stdout, "fixture-ready").await;
    let watched = open_for_wait(child.process_id());
    assert_eq!(unsafe { WaitForSingleObject(watched.as_raw_handle(), 0) }, WAIT_TIMEOUT);
    timeout(DEADLINE, child.cancel()).await.unwrap().unwrap();
    assert_eq!(unsafe { WaitForSingleObject(watched.as_raw_handle(), 0) }, WAIT_OBJECT_0);
    expect_pipe_close(stdout).await;
}

#[tokio::test]
async fn windows_acp_isolated_host_exit_kills_the_job() {
    let mut host = tokio::process::Command::new(std::env::current_exe().unwrap())
        .args(exact(EXIT_HOST))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let mut stdout = BufReader::new(host.stdout.take().unwrap());
    let text = wait_for_line(&mut stdout, "fixture-pid:").await;
    let pid = text.strip_prefix("fixture-pid:").unwrap().parse().unwrap();
    let watched = open_for_wait(pid);
    assert_eq!(unsafe { WaitForSingleObject(watched.as_raw_handle(), 0) }, WAIT_TIMEOUT);
    host.stdin.take().unwrap().write_all(b"exit\n").await.unwrap();
    assert!(timeout(DEADLINE, host.wait()).await.unwrap().unwrap().success());
    let exited = tokio::task::spawn_blocking(move || unsafe {
        WaitForSingleObject(watched.as_raw_handle(), DEADLINE.as_millis() as u32)
    })
    .await
    .unwrap();
    assert_eq!(exited, WAIT_OBJECT_0);
}
