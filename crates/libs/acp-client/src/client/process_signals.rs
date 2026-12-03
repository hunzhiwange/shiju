//! ACP 代理进程组清理和退出摘要。

use super::*;
#[cfg(unix)]
use std::collections::{HashMap, HashSet};
#[cfg(all(unix, not(target_os = "linux")))]
use std::process::Command as StdCommand;
#[cfg(target_os = "linux")]
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

#[cfg(all(not(windows), not(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))))]
pub(crate) type AgentChild = Child;

#[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
pub(crate) struct AgentChild {
    process: Option<Child>,
    auggie_stage: Option<Box<dyn crate::auggie_linux_io::ProcessLease>>,
}

#[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
impl AgentChild {
    pub(super) fn ordinary(process: Child) -> Self {
        Self { process: Some(process), auggie_stage: None }
    }

    pub(super) fn with_auggie<T: crate::auggie_linux_io::ProcessLease + 'static>(
        process: Child,
        mut stage: T,
    ) -> Self {
        stage.started();
        Self { process: Some(process), auggie_stage: Some(Box::new(stage)) }
    }

    pub(super) fn release_auggie_stage(&mut self) {
        // Callers reach this after wait(), but retain the lease if a future
        // call site supplies only a signal or timeout instead of an exit receipt.
        let reaped =
            self.process.as_mut().is_some_and(|process| matches!(process.try_wait(), Ok(Some(_))));
        if reaped && let Some(mut stage) = self.auggie_stage.take() {
            stage.reaped();
        }
    }
}

#[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
impl std::ops::Deref for AgentChild {
    type Target = Child;

    fn deref(&self) -> &Self::Target {
        self.process.as_ref().expect("live ACP child handle")
    }
}

#[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
impl std::ops::DerefMut for AgentChild {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.process.as_mut().expect("live ACP child handle")
    }
}

#[cfg(all(target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
impl Drop for AgentChild {
    fn drop(&mut self) {
        if let Some(mut stage) = self.auggie_stage.take()
            && let Some(mut process) = self.process.take()
        {
            if matches!(process.try_wait(), Ok(Some(_))) {
                stage.reaped();
                return;
            }
            if let Some(pid) = process.id() {
                // The Bubblewrap supervisor owns this session and PID namespace.
                unsafe { libc::kill(-(pid as libc::pid_t), libc::SIGKILL) };
                let _ = process.start_kill();
            }
            if let Ok(runtime) = tokio::runtime::Handle::try_current() {
                runtime.spawn(async move {
                    if process.wait().await.is_ok() {
                        stage.reaped();
                    }
                    drop(stage);
                });
            }
            // Without a runtime, kill_on_drop still requests termination, but
            // no exit is confirmed here. History keeps DIRTY and refuses resume.
        }
    }
}

#[cfg(all(test, target_os = "linux", target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[path = "auggie_process_lease_tests.rs"]
mod auggie_process_lease_tests;

#[cfg(windows)]
pub(crate) struct AgentChild {
    pub(super) job: acp_host_io::windows_job::WindowsJob,
    pub(super) process: tokio::process::Child,
    pub(super) grok_launch: Option<acp_agent_registry::grok_windows::LaunchLease>,
    pub(super) junie_launch: Option<acp_agent_registry::junie_windows::LaunchLease>,
}

#[cfg(windows)]
impl std::ops::Deref for AgentChild {
    type Target = tokio::process::Child;

    fn deref(&self) -> &Self::Target {
        &self.process
    }
}

#[cfg(windows)]
impl std::ops::DerefMut for AgentChild {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.process
    }
}

#[cfg(windows)]
pub(super) struct ProcessCleanupTargets;

#[cfg(windows)]
pub(super) fn process_cleanup_targets(_process_id: Option<u32>) -> ProcessCleanupTargets {
    ProcessCleanupTargets
}

#[cfg(not(windows))]
#[derive(Clone, Debug, Default)]
pub(super) struct ProcessCleanupTargets {
    pub(super) process_groups: Vec<u32>,
    pub(super) processes: Vec<u32>,
    #[cfg(target_os = "linux")]
    linux_processes: HashMap<(u32, u64), std::sync::Arc<OwnedFd>>,
}

#[cfg(not(windows))]
impl ProcessCleanupTargets {
    fn from_root(process_id: Option<u32>) -> Self {
        let mut targets = Self::default();
        if let Some(process_id) = process_id {
            targets.push_process_group(process_id);
            targets.push_process(process_id);
        }
        targets
    }

    pub(super) fn extend(&mut self, other: Self) {
        for process_group_id in other.process_groups {
            self.push_process_group(process_group_id);
        }
        for process_id in other.processes {
            self.push_process(process_id);
        }
        #[cfg(target_os = "linux")]
        self.linux_processes.extend(other.linux_processes);
    }

    fn push_process_group(&mut self, process_group_id: u32) {
        if process_group_id == 0 || self.process_groups.contains(&process_group_id) {
            return;
        }
        self.process_groups.push(process_group_id);
    }

    fn push_process(&mut self, process_id: u32) {
        if process_id == 0 || self.processes.contains(&process_id) {
            return;
        }
        self.processes.push(process_id);
    }
}

#[cfg(unix)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ProcessTableEntry {
    process_id: u32,
    parent_process_id: u32,
    process_group_id: u32,
    #[cfg(target_os = "linux")]
    session_id: u32,
    #[cfg(target_os = "linux")]
    start_time: u64,
}

/// 捕获代理进程及其当前子孙进程的清理目标。
///
/// Linux 同时查找进程会话成员和当前子孙进程，并用 pidfd 固定目标身份。
/// 其他 Unix 平台保留进程树和进程组的快照。
#[cfg(not(windows))]
pub(super) fn process_cleanup_targets(process_id: Option<u32>) -> ProcessCleanupTargets {
    let targets = ProcessCleanupTargets::from_root(process_id);
    #[cfg(unix)]
    let mut targets = targets;

    #[cfg(unix)]
    if let Some(process_id) = process_id
        && let Some(entries) = load_process_table_entries()
    {
        let selected = process_cleanup_targets_from_entries(process_id, &entries);
        #[cfg(target_os = "linux")]
        let mut selected = selected;
        #[cfg(target_os = "linux")]
        {
            let owned: HashSet<_> = selected.processes.iter().copied().collect();
            for entry in entries.iter().filter(|entry| owned.contains(&entry.process_id)) {
                if let Some(handle) = open_process_handle(entry) {
                    selected.linux_processes.insert(
                        (entry.process_id, entry.start_time),
                        std::sync::Arc::new(handle),
                    );
                }
            }
        }
        targets.extend(selected);
    }

    targets
}

#[cfg(all(unix, not(target_os = "linux")))]
fn load_process_table_entries() -> Option<Vec<ProcessTableEntry>> {
    let output = StdCommand::new("ps").args(["-axo", "pid=,ppid=,pgid="]).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let output = String::from_utf8_lossy(&output.stdout);
    Some(parse_process_table_entries(&output))
}

#[cfg(target_os = "linux")]
fn load_process_table_entries() -> Option<Vec<ProcessTableEntry>> {
    Some(
        std::fs::read_dir("/proc").ok()?
            .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse::<u32>().ok())
            .filter_map(read_linux_process_entry)
            .collect(),
    )
}

#[cfg(target_os = "linux")]
fn read_linux_process_entry(process_id: u32) -> Option<ProcessTableEntry> {
    let stat = std::fs::read(format!("/proc/{process_id}/stat")).ok()?;
    parse_linux_process_stat(process_id, &stat)
}

#[cfg(target_os = "linux")]
pub(super) fn parse_linux_process_stat(process_id: u32, stat: &[u8]) -> Option<ProcessTableEntry> {
    // The command name can contain spaces, closing parentheses or non-UTF-8 bytes.
    let command_end = stat.iter().rposition(|&byte| byte == b')')?;
    let fields = std::str::from_utf8(&stat[command_end + 1..]).ok()?;
    let mut fields = fields.split_ascii_whitespace();
    fields.next()?; // state (field 3)
    Some(ProcessTableEntry {
        process_id,
        parent_process_id: fields.next()?.parse().ok()?,
        process_group_id: fields.next()?.parse().ok()?,
        session_id: fields.next()?.parse().ok()?,
        start_time: fields.nth(15)?.parse().ok()?, // field 22
    })
}

#[cfg(target_os = "linux")]
fn open_process_handle(entry: &ProcessTableEntry) -> Option<OwnedFd> {
    let raw = unsafe { libc::syscall(libc::SYS_pidfd_open, entry.process_id as libc::pid_t, 0u32) };
    if raw < 0 {
        return None;
    }
    let handle = unsafe { OwnedFd::from_raw_fd(raw as i32) };
    // Only retain the handle if the process identified by the snapshot still exists.
    let current = read_linux_process_entry(entry.process_id)?;
    (current.start_time == entry.start_time).then_some(handle)
}

#[cfg(target_os = "linux")]
pub(super) fn linux_child_has_exited(process_id: u32) -> std::io::Result<bool> {
    // Keep the child's PID reserved until the session has been scanned and signaled.
    loop {
        let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
        let result = unsafe {
            libc::waitid(
                libc::P_PID,
                process_id,
                &mut info,
                libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
            )
        };
        if result == 0 {
            return Ok(info.si_signo != 0);
        }
        let error = std::io::Error::last_os_error();
        if error.kind() != std::io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
}

#[cfg(target_os = "linux")]
pub(super) async fn wait_for_linux_child_exit(process_id: u32, duration: Duration) {
    let _ = timeout(duration, async {
        while matches!(linux_child_has_exited(process_id), Ok(false)) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
}

#[cfg(all(unix, any(test, not(target_os = "linux"))))]
pub(super) fn parse_process_table_entries(input: &str) -> Vec<ProcessTableEntry> {
    input
        .lines()
        .filter_map(|line| {
            let mut columns = line.split_whitespace();
            let process_id = columns.next()?.parse::<u32>().ok()?;
            let parent_process_id = columns.next()?.parse::<u32>().ok()?;
            let process_group_id = columns.next()?.parse::<u32>().ok()?;
            Some(ProcessTableEntry {
                process_id, parent_process_id, process_group_id,
                #[cfg(target_os = "linux")]
                session_id: columns.next().and_then(|value| value.parse().ok()).unwrap_or(0),
                #[cfg(target_os = "linux")]
                start_time: 0,
            })
        })
        .collect()
}

#[cfg(unix)]
pub(super) fn process_cleanup_targets_from_entries(
    root_process_id: u32,
    entries: &[ProcessTableEntry],
) -> ProcessCleanupTargets {
    let mut targets = ProcessCleanupTargets::from_root(Some(root_process_id));
    let mut children_by_parent: HashMap<u32, Vec<ProcessTableEntry>> = HashMap::new();
    for entry in entries {
        children_by_parent.entry(entry.parent_process_id).or_default().push(*entry);
    }

    let mut seen = HashSet::new();
    seen.insert(root_process_id);
    let mut pending = vec![root_process_id];
    for entry in entries {
        let owned = entry.process_group_id == root_process_id;
        #[cfg(target_os = "linux")]
        let owned = owned || entry.session_id == root_process_id;
        if !owned || !seen.insert(entry.process_id) {
            continue;
        }
        targets.push_process(entry.process_id);
        if entry.process_group_id == root_process_id {
            targets.push_process_group(entry.process_group_id);
        }
        pending.push(entry.process_id);
    }

    while let Some(parent_process_id) = pending.pop() {
        let Some(children) = children_by_parent.get(&parent_process_id) else {
            continue;
        };
        for child in children {
            if !seen.insert(child.process_id) {
                continue;
            }
            targets.push_process(child.process_id);
            #[cfg(not(target_os = "linux"))]
            targets.push_process_group(child.process_group_id);
            #[cfg(target_os = "linux")]
            if child.process_id == child.process_group_id {
                targets.push_process_group(child.process_group_id);
            }
            pending.push(child.process_id);
        }
    }

    targets
}

/// 清理代理进程树。
///
/// 调用方应尽量在开始关闭前捕获目标；即使父进程稍后退出导致孙进程被系统接管，
/// 这里仍会按之前记录的 pid/pgid 做最后收敛。
#[cfg(any(test, not(target_os = "linux")))]
#[cfg(not(windows))]
pub(super) async fn cleanup_process_targets(targets: ProcessCleanupTargets) {
    send_terminate_signal_to_process_targets(&targets);
    tokio::time::sleep(Duration::from_millis(150)).await;
    send_kill_signal_to_process_targets(&targets);
}

#[cfg(not(windows))]
pub(super) fn send_terminate_signal_to_process_targets(targets: &ProcessCleanupTargets) {
    #[cfg(target_os = "linux")]
    signal_linux_processes(targets, libc::SIGTERM);
    #[cfg(not(target_os = "linux"))]
    for process_group_id in &targets.process_groups {
        send_terminate_signal_to_process_group(Some(*process_group_id));
    }
    #[cfg(not(target_os = "linux"))]
    for process_id in &targets.processes {
        send_terminate_signal_to_process(Some(*process_id));
    }
}

#[cfg(not(windows))]
pub(super) fn send_kill_signal_to_process_targets(targets: &ProcessCleanupTargets) {
    #[cfg(target_os = "linux")]
    signal_linux_processes(targets, libc::SIGKILL);
    #[cfg(not(target_os = "linux"))]
    for process_group_id in &targets.process_groups {
        send_kill_signal_to_process_group(Some(*process_group_id));
    }
    #[cfg(not(target_os = "linux"))]
    for process_id in &targets.processes {
        send_kill_signal_to_process(Some(*process_id));
    }
}

#[cfg(target_os = "linux")]
fn signal_linux_processes(targets: &ProcessCleanupTargets, signal: i32) {
    for handle in targets.linux_processes.values() {
        unsafe {
            libc::syscall(
                libc::SYS_pidfd_send_signal,
                handle.as_raw_fd(),
                signal,
                std::ptr::null::<libc::siginfo_t>(),
                0u32,
            );
        }
    }
}

/// 向 Unix 进程组发送 `SIGTERM`。
///
/// `process_group_id` 为 `None` 时不会执行任何操作；发送失败会被忽略，因为
/// 进程可能已经退出。
#[cfg(all(unix, any(test, not(target_os = "linux"))))]
pub(super) fn send_terminate_signal_to_process_group(process_group_id: Option<u32>) {
    let _ = send_signal_to_process_group(process_group_id, libc::SIGTERM);
}

/// 非 Unix 平台的 `SIGTERM` 占位实现。
#[cfg(not(any(unix, windows)))]
pub(super) fn send_terminate_signal_to_process_group(_process_group_id: Option<u32>) {}

#[cfg(all(unix, not(target_os = "linux")))]
fn send_terminate_signal_to_process(process_id: Option<u32>) {
    let _ = send_signal_to_process(process_id, libc::SIGTERM);
}

#[cfg(not(any(unix, windows)))]
fn send_terminate_signal_to_process(_process_id: Option<u32>) {}

/// 向 Unix 进程组发送 `SIGKILL`。
///
/// 用于温和终止超时后的兜底清理，确保代理子进程不会继续持有工作区资源。
#[cfg(all(unix, any(test, not(target_os = "linux"))))]
pub(super) fn send_kill_signal_to_process_group(process_group_id: Option<u32>) {
    let _ = send_signal_to_process_group(process_group_id, libc::SIGKILL);
}

/// 非 Unix 平台的 `SIGKILL` 占位实现。
#[cfg(not(any(unix, windows)))]
pub(super) fn send_kill_signal_to_process_group(_process_group_id: Option<u32>) {}

#[cfg(all(unix, not(target_os = "linux")))]
fn send_kill_signal_to_process(process_id: Option<u32>) {
    let _ = send_signal_to_process(process_id, libc::SIGKILL);
}

#[cfg(not(any(unix, windows)))]
fn send_kill_signal_to_process(_process_id: Option<u32>) {}

#[cfg(all(unix, any(test, not(target_os = "linux"))))]
fn send_signal_to_process_group(process_group_id: Option<u32>, signal: i32) -> bool {
    let Some(process_group_id) = process_group_id else {
        return false;
    };
    #[cfg(target_os = "linux")]
    if !(2..=i32::MAX as u32).contains(&process_group_id)
        || process_group_id == unsafe { libc::getpgrp() } as u32
    {
        return false;
    }
    let result = unsafe { libc::kill(-(process_group_id as i32), signal) };
    if result == 0 {
        return true;
    }
    matches!(std::io::Error::last_os_error().raw_os_error(), Some(libc::ESRCH))
}

#[cfg(all(unix, not(target_os = "linux")))]
fn send_signal_to_process(process_id: Option<u32>, signal: i32) -> bool {
    let Some(process_id) = process_id else {
        return false;
    };
    let result = unsafe { libc::kill(process_id as i32, signal) };
    if result == 0 {
        return true;
    }
    matches!(std::io::Error::last_os_error().raw_os_error(), Some(libc::ESRCH))
}

/// 从子进程退出状态构造生命周期摘要。
///
/// 返回值包含退出码和 Unix 信号名；没有退出状态时字段为空。
pub(super) fn child_exit_summary(status: Option<&ExitStatus>) -> ChildExitSummary {
    ChildExitSummary {
        exit_code: status.and_then(ExitStatus::code),
        signal: exit_signal_name(status),
    }
}

#[cfg(unix)]
fn exit_signal_name(status: Option<&ExitStatus>) -> Option<String> {
    use std::os::unix::process::ExitStatusExt;

    status.and_then(|value| value.signal()).map(|signal| format!("SIG{signal}"))
}

#[cfg(not(unix))]
fn exit_signal_name(_status: Option<&ExitStatus>) -> Option<String> {
    None
}
