use super::*;

pub(super) type PromptControlFuture<'a> = Pin<Box<dyn std::future::Future<Output = ()> + 'a>>;

pub(super) fn control_future<'a>(
    client: &'a AcpClient,
    connection: &'a acp::ClientSideConnection,
    command: ActorCommand,
    active_session_id: &str,
    active_cwd: &Path,
) -> Result<PromptControlFuture<'a>, ActorCommand> {
    let invalid_target = |id: &str, cwd: &Path| id != active_session_id || cwd != active_cwd;
    match command {
        ActorCommand::SetSessionMode { session_id, cwd, mode_id, response_tx } => {
            let invalid = invalid_target(&session_id, &cwd);
            Ok(Box::pin(async move {
                let result = if invalid {
                    Err(AcpError::Prompt(
                        "cannot switch another session during an active prompt".into(),
                    ))
                } else {
                    client.confirmed_mode_control(connection, &session_id, &mode_id).await
                };
                let _ = response_tx.send(result);
            }))
        }
        ActorCommand::SetSessionConfigValue { response_tx, .. } => Ok(Box::pin(async move {
            let _ = response_tx.send(Err(AcpError::SetSessionConfigOption(
                "Cannot edit native options during an active prompt".into(),
            )));
        })),
        ActorCommand::SetSessionModel { session_id, cwd, model, response_tx } => {
            let invalid = invalid_target(&session_id, &cwd);
            Ok(Box::pin(async move {
                let result = if invalid {
                    Err(AcpError::SetSessionModel(
                        "cannot switch another session during an active prompt".into(),
                    ))
                } else {
                    connection
                        .set_session_model(acp::SetSessionModelRequest::new(session_id, model))
                        .await
                        .map(|_| crate::ModelControlEvidence::Acknowledged)
                        .map_err(|error| AcpError::SetSessionModel(error.to_string()))
                };
                let _ = response_tx.send(result);
            }))
        }
        ActorCommand::SetSessionConfigOption {
            session_id,
            cwd,
            option_name,
            value_id,
            response_tx,
        } => {
            let invalid = invalid_target(&session_id, &cwd);
            Ok(Box::pin(async move {
                let result = if invalid {
                    Err(AcpError::SetSessionConfigOption(
                        "cannot switch another session during an active prompt".into(),
                    ))
                } else {
                    client
                        .confirmed_config_control(connection, &session_id, &option_name, &value_id)
                        .await
                };
                let _ = response_tx.send(result);
            }))
        }
        other => Err(other),
    }
}
