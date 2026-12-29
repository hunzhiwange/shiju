#[path = "fixtures/collaboration_gateway.rs"]
mod fixture;

use fixture::{AGENT, Gateway, TASK};
use serde_json::Value;
use std::time::{Duration, Instant};

fn result(out: &str) -> Value {
    let mut lines: Vec<Value> =
        out.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    let last = lines.pop().expect("missing JSONL result");
    assert_eq!(last["type"], "result");
    for event in &lines {
        assert_eq!(event["type"], "progress");
        for field in ["request_id", "parent_session_id", "run_id"] {
            assert_eq!(event[field], last[field]);
        }
    }
    if last["exit"] == "succeeded" {
        assert!(!lines.is_empty());
    }
    last
}

fn ids(snapshot: &Value) -> (&str, &str) {
    (snapshot["parent_session_id"].as_str().unwrap(), snapshot["run_id"].as_str().unwrap())
}

fn check_delivery(snapshot: &Value) {
    assert_eq!(snapshot["status"], "succeeded");
    let attempts = snapshot["attempts"].as_array().unwrap();
    let children: Vec<_> = attempts.iter().filter(|a| a["child_session_id"].is_string()).collect();
    assert_eq!(children.len(), 1);
    let child = children[0];
    assert_eq!(child["agent_key"], "craft43");
    assert_eq!(child["status"], "succeeded");
    let (parent, run) = ids(snapshot);
    let session = child["child_session_id"].as_str().unwrap();
    assert!(!session.is_empty() && session != parent);
    eprintln!("parent={parent} run={run} step={} child={session}", child["step_id"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn collab_43_agent_outputs_and_failure() {
    let mut gateway = Gateway::start().await;
    let (help, _) = gateway.spawn(&["agent", "--help"], "").finish(true);
    for flag in ["--collaborate", "--with-agent", "--jsonl"] {
        assert!(help.contains(flag));
    }
    let (plain, progress) = gateway.spawn(AGENT, "").finish(true);
    assert_eq!(plain.lines().count(), 1);
    assert_eq!(plain.matches("尚未验收").count(), 1);
    assert!(progress.contains("parent_session_id=") && progress.contains("run_id="));
    let mut args = AGENT.to_vec();
    args.push("--jsonl");
    let (out, err) = gateway.spawn(&args, "").finish(true);
    assert!(err.contains("request_id="));
    let done = result(&out);
    assert_eq!(done["exit"], "succeeded");
    assert_eq!(done["answer"], plain.trim());
    check_delivery(&done["snapshot"]);
    gateway.assert_deliveries(2);
    let (out, err) = gateway
        .spawn(&["agent", "--collaborate", "--jsonl", "-m", "实现上文方案"], "")
        .finish(false);
    assert_ne!(result(&out)["exit"], "succeeded");
    assert!(!err.is_empty());
    gateway.assert_deliveries(2);
    let (out, err) = gateway.spawn(&["agent", "-m", "ordinary43"], "").finish(true);
    assert_eq!(out.matches("answer43").count(), 1);
    assert!(!err.contains("run_id="));
    gateway.assert_deliveries(2);
    gateway.interactive_start();
    gateway.assert_deliveries(2);
    gateway.process.child.kill().unwrap();
    gateway.process.child.wait().unwrap();
    gateway.process.stdout();
    gateway.process.stderr();
    let (out, _) = gateway.spawn(&args, "").finish(false);
    assert_eq!(result(&out)["exit"], "unavailable");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn collab_43_workbench_detach_replay_resume_and_terminal_start() {
    let gateway = Gateway::start().await;
    let start = ["start", "--request-id", "once43"];
    assert_eq!(gateway.workbench(&start, TASK, false)["code"], "invalid_request");
    assert_eq!(gateway.calls(), 0);
    let mut confirmed = start.to_vec();
    confirmed.push("--yes");
    let accepted = gateway.workbench(&confirmed, TASK, true);
    let (parent, run) = ids(&accepted);
    gateway.child_query(parent, run);
    // Start has already exited and closed its stream. Reattach using the same request.
    let replay = gateway.workbench(&confirmed, TASK, true);
    assert_eq!(ids(&replay), (parent, run));
    gateway.workbench(&confirmed, "different payload", false);
    let done = gateway.workbench(&["wait", parent, "--run-id", run], "", true);
    check_delivery(&done);
    assert_eq!(done["request_id"], "once43");
    assert_eq!(gateway.terminal(Some(parent)), done);
    assert_eq!(gateway.workbench(&["status", parent, "--run-id", run], "", true), done);
    gateway.assert_deliveries(1);
    let terminal = gateway.terminal(None);
    check_delivery(&terminal);
    let (other, id) = ids(&terminal);
    assert_ne!(other, parent);
    assert_ne!(id, run);
    assert_eq!(gateway.workbench(&["status", other, "--run-id", id], "", true), terminal);
    gateway.assert_deliveries(2);
    eprintln!("project={} child dispatches={}", gateway.project, gateway.calls());
    gateway.process.stdout();
    gateway.process.stderr();
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn collab_43_interrupt_only_stops_observed_run() {
    let gateway = Gateway::start().await;
    let other = gateway.workbench(&["start", "--yes", "--with-agent", "craft43"], "hold43", true);
    let mut process = gateway.spawn(
        &["agent", "--collaborate", "--with-agent", "craft43", "--jsonl", "-m", "实现 hold43"],
        "",
    );
    let deadline = Instant::now() + Duration::from_secs(40);
    let active = loop {
        assert!(
            process.child.try_wait().unwrap().is_none() && Instant::now() < deadline,
            "{}",
            process.stderr()
        );
        if gateway.calls() == 2
            && let Some(frame) = process
                .stdout()
                .lines()
                .rev()
                .find_map(|line| serde_json::from_str::<Value>(line).ok())
            && frame["snapshot"]["status"] == "running"
        {
            let (p, r) = ids(&frame);
            let status = gateway.workbench(&["status", p, "--run-id", r], "", true);
            if status["seq"] == frame["snapshot"]["seq"] {
                break frame;
            }
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    };
    assert!(
        std::process::Command::new("/bin/kill")
            .args(["-INT", &process.child.id().to_string()])
            .status()
            .unwrap()
            .success()
    );
    let (out, _) = process.finish(false);
    let cancelled = result(&out);
    assert_eq!(ids(&cancelled), ids(&active));
    let (parent, run) = ids(&active);
    assert_eq!(
        gateway.workbench(&["wait", parent, "--run-id", run], "", true)["status"],
        "cancelled"
    );
    let (p, r) = ids(&other);
    assert_ne!(run, r);
    let still_running = gateway.workbench(&["status", p, "--run-id", r], "", true);
    assert_eq!(still_running["status"], "running");
    let seq = still_running["seq"].to_string();
    gateway.workbench(&["stop", p, "--run-id", r, "--expected-seq", &seq, "--yes"], "", true);
    assert_eq!(gateway.workbench(&["wait", p, "--run-id", r], "", true)["status"], "cancelled");
    eprintln!("SIGINT run={run} workbench stop={r} dispatches={}", gateway.calls());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn collab_43_disconnect_does_not_cancel_or_replay() {
    let gateway = Gateway::start().await;
    let mut observer = gateway.spawn(
        &["agent", "--collaborate", "--with-agent", "craft43", "--jsonl", "-m", "实现 hold43"],
        "",
    );
    let deadline = Instant::now() + Duration::from_secs(40);
    let frame = loop {
        assert!(
            observer.child.try_wait().unwrap().is_none() && Instant::now() < deadline,
            "{}",
            observer.stderr()
        );
        if gateway.calls() == 1
            && let Some(progress) = observer
                .stdout()
                .lines()
                .rev()
                .find_map(|line| serde_json::from_str::<Value>(line).ok())
            && progress["snapshot"]["status"] == "running"
        {
            break progress;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    };
    let (parent, run) = ids(&frame);
    drop(observer);
    let status = gateway.workbench(&["status", parent, "--run-id", run], "", true);
    assert_eq!(status["status"], "running");
    let seq = status["seq"].to_string();
    gateway.workbench(
        &["stop", parent, "--run-id", run, "--expected-seq", &seq, "--yes"],
        "",
        true,
    );
    assert_eq!(
        gateway.workbench(&["wait", parent, "--run-id", run], "", true)["status"],
        "cancelled"
    );
    assert_eq!(gateway.calls(), 1);
}
