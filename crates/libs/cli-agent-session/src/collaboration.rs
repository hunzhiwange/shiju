use anyhow::{Result, bail, ensure};
use cli_gateway_transport::{
    collaboration::{
        CollaborationEvent, CollaborationExit, CollaborationResult, CollaborationWait,
    },
    gateway::GatewayUiRuntime,
};
use std::io::Write;
use vw_api_session::{
    CollaborationCatalog, CollaborationIntent, CollaborationMode, CollaborationSelection,
    CollaborationStatus,
};
use vw_gateway_client::{CollaborationClientError, GatewayChatStreamRequest};

pub(super) fn intent(
    catalog: &CollaborationCatalog,
    message: &str,
    keys: &[String],
) -> Result<CollaborationIntent> {
    for key in keys {
        let mut matches = catalog.agents.iter().filter(|a| a.key == *key);
        let Some(agent) = matches.next() else {
            bail!("invalid_input");
        };
        ensure!(matches.next().is_none() && !key.trim().is_empty(), "invalid_input");
        if let Some(reason) = agent.unavailable_reason {
            bail!("{}", session_ui_types::collaboration_error_code(reason));
        }
    }
    ensure!(catalog.agents.iter().any(|a| a.unavailable_reason.is_none()), "no_candidates");
    let mode = if catalog.modes.contains(&CollaborationMode::Plan) {
        CollaborationMode::Plan
    } else {
        ensure!(
            !keys.is_empty() && catalog.modes.contains(&CollaborationMode::Direct),
            "insufficient_capability"
        );
        CollaborationMode::Direct
    };
    Ok(CollaborationIntent {
        body: message.into(),
        mode,
        selection: (!keys.is_empty()).then(|| CollaborationSelection::Keys(keys.to_vec())),
    })
}

pub(super) fn failure(
    request: &str,
    exit: CollaborationExit,
    reason: impl Into<String>,
) -> CollaborationResult {
    CollaborationResult {
        exit,
        request_id: Some(request.into()),
        parent_session_id: None,
        run_id: None,
        snapshot: None,
        answer: None,
        reason: Some(reason.into()),
        chat_terminal: None,
    }
}

pub(super) fn finish(
    result: CollaborationResult,
    jsonl: bool,
    out: &mut impl Write,
    err: &mut impl Write,
) -> Result<()> {
    if jsonl {
        writeln!(out, "{}", result.json_line())?;
        out.flush()?;
    } else {
        if let (Some(parent), Some(run)) = (&result.parent_session_id, &result.run_id) {
            writeln!(
                err,
                "parent_session_id={} run_id={} {:?}",
                session_ui_types::collaboration_line(parent),
                session_ui_types::collaboration_line(run),
                result.exit
            )?;
        }
        if let Some(delivery) =
            result.snapshot.as_ref().and_then(session_ui_types::collaboration_delivery)
        {
            writeln!(err, "{delivery}")?;
        }
        if let Some(answer) = &result.answer {
            writeln!(out, "{answer}")?;
            out.flush()?;
        }
    }
    if !result.exit.success() {
        bail!(
            "collaboration {:?}: {}",
            result.exit,
            result.reason.as_deref().unwrap_or("no final answer")
        );
    }
    Ok(())
}

pub(super) async fn execute(
    rt: &GatewayUiRuntime,
    request: &str,
    message: &str,
    keys: &[String],
    jsonl: bool,
    out: &mut impl Write,
    err: &mut impl Write,
) -> Result<()> {
    use CollaborationExit::*;
    let rejected = |reason: String| failure(request, Rejected, reason);
    let interrupt = tokio::signal::ctrl_c();
    tokio::pin!(interrupt);
    let response = tokio::select! {
        signal = &mut interrupt => {
            signal?;
            return finish(failure(request, Cancelled, "cancelled"), jsonl, out, err);
        }
        response = rt.collaboration_agents() => response,
    };
    let catalog = match response {
        Ok(catalog) => catalog,
        Err(error) => {
            let result = match error {
                CollaborationClientError::Transport(_) => {
                    failure(request, Unavailable, "gateway_unavailable")
                }
                other => rejected(cli_gateway_transport::collaboration::client_reason(&other)),
            };
            return finish(result, jsonl, out, err);
        }
    };
    let body = intent(&catalog, message, keys).and_then(|intent| {
        let base = GatewayChatStreamRequest {
            messages: vec![serde_json::json!({"role":"user","content":message})],
            ..Default::default()
        };
        rt.collaboration_request(&base, &intent).map_err(anyhow::Error::msg)
    });
    let body = match body {
        Ok(body) => body,
        Err(e) => return finish(rejected(e.to_string()), jsonl, out, err),
    };
    writeln!(err, "request_id={request} (approvals and questions require another client)")?;
    let mut active = None;
    let mut observed = None;
    let mut output_error = None;
    let progress = |event: CollaborationEvent<'_>| {
        let CollaborationEvent::Progress(snapshot) = &event else { return true };
        let run = &snapshot.run;
        observed = Some((run.parent_session_id.clone(), run.run_id.clone()));
        active = session_ui_types::collaboration_can_stop(run).then_some(run.seq);
        let write = if jsonl {
            writeln!(out, "{}", event.json_line().expect("progress event"))
                .and_then(|_| out.flush())
        } else {
            writeln!(
                err,
                "parent_session_id={} run_id={} seq={} {:?}{}",
                session_ui_types::collaboration_line(&run.parent_session_id),
                session_ui_types::collaboration_line(&run.run_id),
                run.seq,
                run.status,
                snapshot
                    .attempts
                    .iter()
                    .enumerate()
                    .map(|(i, node)| {
                        let status = session_ui_types::collaboration_step_label(node)
                            .map(str::to_owned)
                            .unwrap_or_else(|| format!("{:?}", node.status));
                        format!(" #{} {status}", i + 1)
                    })
                    .collect::<String>()
            )
        };
        output_error = write.err();
        output_error.is_none()
    };
    let result = tokio::select! {
        result = rt.stream_collaboration(&body, request, CollaborationWait::Terminal, progress) => Some(result),
        signal = &mut interrupt => {
            signal?;
            None
        }
    };
    if let Some(error) = output_error {
        // A closed pipe detaches the observer. It is not a stop request.
        return Err(error.into());
    }
    if let Some(result) = result {
        return finish(result, jsonl, out, err);
    }
    let mut result = failure(request, Interrupted, "stop_unconfirmed");
    if let Some((parent, run)) = observed {
        if let Some(seq) = active
            && let Ok(Ok(snapshot)) = tokio::time::timeout(
                std::time::Duration::from_secs(5),
                rt.stop_collaboration(&parent, &run, seq),
            )
            .await
            && snapshot.run.request_id == request
        {
            if snapshot.run.status == CollaborationStatus::Cancelled {
                result.exit = Cancelled;
                result.reason = Some("cancelled".into());
            }
            result.snapshot = Some(snapshot);
        }
        result.parent_session_id = Some(parent);
        result.run_id = Some(run);
    }
    finish(result, jsonl, out, err)
}
