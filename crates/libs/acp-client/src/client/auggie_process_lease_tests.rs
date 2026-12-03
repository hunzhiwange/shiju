use super::AgentChild;
use crate::auggie_linux_io::ProcessLease;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

#[derive(Default)]
struct Events {
    started: AtomicUsize,
    reaped: AtomicUsize,
}

struct Lease(Arc<Events>);

impl ProcessLease for Lease {
    fn started(&mut self) {
        self.0.started.fetch_add(1, Ordering::SeqCst);
    }

    fn reaped(&mut self) {
        self.0.reaped.fetch_add(1, Ordering::SeqCst);
    }
}

fn waiting_child() -> tokio::process::Child {
    tokio::process::Command::new("/bin/sh")
        .args(["-c", "read line"])
        .stdin(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .unwrap()
}

#[tokio::test]
async fn acp_linux_auggie_process_lease_never_checkpoints_a_running_child() {
    let events = Arc::new(Events::default());
    let mut child = AgentChild::with_auggie(waiting_child(), Lease(events.clone()));
    assert_eq!(events.started.load(Ordering::SeqCst), 1);
    child.release_auggie_stage();
    assert_eq!(events.reaped.load(Ordering::SeqCst), 0);
    child.start_kill().unwrap();
    child.wait().await.unwrap();
    child.release_auggie_stage();
    child.release_auggie_stage();
    assert_eq!(events.reaped.load(Ordering::SeqCst), 1);
    drop(child);
    assert_eq!(events.reaped.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn acp_linux_auggie_dropped_child_keeps_lease_until_real_wait_completes() {
    let events = Arc::new(Events::default());
    let child = AgentChild::with_auggie(waiting_child(), Lease(events.clone()));
    drop(child);
    tokio::time::timeout(std::time::Duration::from_secs(2), async {
        while events.reaped.load(Ordering::SeqCst) == 0 {
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(events.started.load(Ordering::SeqCst), 1);
    assert_eq!(events.reaped.load(Ordering::SeqCst), 1);
}
