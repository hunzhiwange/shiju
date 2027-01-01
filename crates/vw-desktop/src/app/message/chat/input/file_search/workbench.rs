use crate::app::cli_workbench;
use desktop_chat_input::input_panel::workbench_task_shortcut::model_reference;
use desktop_session::message::chat::input::popovers::{
    WorkbenchCandidate as Candidate, WorkbenchTaskMode as Mode,
};
use session_ui_types::{CollaborationDraftSnapshot, WorkbenchRuntime as Runtime, WorkbenchTarget};
use vw_gateway_client::{
    GatewayClient,
    cli_workbench::{AcpModelSource, SHIJU_CLI_APP_ID},
};

// Workbench profiles and controlled collaboration roles have separate catalogs.
pub(in crate::app::message::chat::input) async fn profiles(
    client: &GatewayClient,
    directory: &str,
    modes: &[Mode],
    backends: &[String],
) -> Result<Vec<Candidate>, ()> {
    let Some(project) = client.cli_workbench_registered_project(directory).await.map_err(|_| ())?
    else {
        return Ok(Vec::new());
    };
    let candidate = |key: &str, label: &str, runtime| Candidate {
        key: key.to_owned(),
        label: label.to_owned(),
        target: WorkbenchTarget {
            project: project.clone(),
            directory: directory.to_owned(),
            runtime,
        },
    };
    let acp = async {
        let mut entries = Vec::new();
        if modes.iter().any(|mode| matches!(mode, Mode::Acp(_))) {
            let agents =
                cli_workbench::load_agent_profiles(client.clone(), Some(directory), backends)
                    .await?;
            for agent in agents {
                let Some(backend) = agent.matching_backend(None).filter(|id| *id != "employee-acp")
                else {
                    continue;
                };
                for source in modes.iter().filter_map(|mode| mode.model_source()) {
                    if !agent.supports(source) {
                        continue;
                    }
                    let runtime = match source {
                        AcpModelSource::SessionModel => {
                            Runtime::ClientAcp { backend: backend.into(), model: None }
                        }
                        AcpModelSource::CliLocal => {
                            Runtime::NativeAcp { backend: backend.into(), selection: None }
                        }
                    };
                    entries.push(candidate(&agent.key, agent.label(), runtime));
                }
            }
        }
        Ok::<_, ()>(entries)
    };
    let tui = async {
        let mut entries = Vec::new();
        if modes.contains(&Mode::Tui) {
            let catalog = client.cli_workbench_terminal_catalog().await.map_err(|_| ())?;
            if catalog.available {
                for app in catalog.native_apps {
                    if app.supports_initial_prompt && app.id != SHIJU_CLI_APP_ID {
                        entries.push(candidate(&app.id, &app.name, Runtime::Tui));
                    }
                }
                entries.sort_by(|a, b| a.label.cmp(&b.label).then(a.key.cmp(&b.key)));
            }
        }
        Ok::<_, ()>(entries)
    };
    let (acp, tui) = tokio::join!(acp, tui);
    let failed = acp.is_err() || tui.is_err();
    let mut entries = acp.unwrap_or_default();
    entries.extend(tui.unwrap_or_default());
    if failed && entries.is_empty() {
        return Err(());
    }
    Ok(entries)
}

// Options belong to a particular mention, not the profile returned by the gateway.
fn available(
    current: &[Candidate],
    mention: &vw_api_session::CollaborationMention,
    target: &WorkbenchTarget,
) -> bool {
    current.iter().any(|candidate| {
        candidate.key == mention.key
            && mention.label.strip_prefix('@') == Some(candidate.label.as_str())
            && candidate.target.project == target.project
            && candidate.target.directory == target.directory
            && match (&candidate.target.runtime, &target.runtime) {
                (Runtime::Tui, Runtime::Tui) => true,
                (Runtime::ClientAcp { backend: a, .. }, Runtime::ClientAcp { backend: b, .. })
                | (Runtime::NativeAcp { backend: a, .. }, Runtime::NativeAcp { backend: b, .. }) => a == b,
                _ => false,
            }
    })
}

pub(in crate::app::message::chat) async fn validate(
    client: &GatewayClient,
    directory: &str,
    draft: &CollaborationDraftSnapshot,
) -> Result<(), &'static str> {
    let modes = Mode::ALL
        .into_iter()
        .filter(|mode| draft.workbench.values().any(|t| Mode::for_runtime(&t.runtime) == *mode))
        .collect::<Vec<_>>();
    // Recheck every bound target without waiting for unrelated ACP backends.
    let backends = draft
        .workbench
        .values()
        .filter_map(|target| match &target.runtime {
            Runtime::ClientAcp { backend, .. } | Runtime::NativeAcp { backend, .. } => {
                Some(backend.clone())
            }
            Runtime::Tui => None,
        })
        .collect::<Vec<_>>();
    let current =
        profiles(client, directory, &modes, &backends).await.map_err(|_| "gateway_unavailable")?;
    check_bindings(draft, &current)
}

fn check_bindings(
    draft: &CollaborationDraftSnapshot,
    current: &[Candidate],
) -> Result<(), &'static str> {
    for mention in &draft.mentions {
        let Some(target) = draft.workbench.get(&mention.start) else { continue };
        if !available(current, mention, target) {
            return Err("identity_conflict");
        }
        match &target.runtime {
            Runtime::NativeAcp { backend, selection: Some(selection) } => {
                if selection.backend != *backend || selection.validate().is_err() {
                    return Err("invalid_input");
                }
            }
            Runtime::ClientAcp { model, .. } => {
                // The picker pins even "use current model" at selection time.
                if model.as_deref().and_then(|id| model_reference(id, &[])).is_none() {
                    return Err("missing_model");
                }
            }
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "workbench_tests.rs"]
mod tests;
