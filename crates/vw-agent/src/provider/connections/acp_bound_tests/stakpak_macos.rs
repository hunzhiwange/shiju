use super::{Gateway, Method, StatusCode, Turn, Value, json};
use std::{future::Future, time::Duration};

const PROBE_PATH: &str = "stakpak-bound-probe.txt";

pub(super) async fn with_tool_approval(
    send: impl Future<Output = Result<reqwest::Response, &'static str>>,
    gateway: &Gateway,
    key: &str,
    session: &str,
    turn: &Turn,
) -> Result<reqwest::Response, &'static str> {
    if key != "stakpak" || !turn.prompt.starts_with("Read stakpak-bound-probe.txt ") {
        return send.await;
    }
    let approve = async {
        let id = tokio::time::timeout(super::super::TIMEOUT, async {
            loop {
                let response = gateway
                    .send(Method::GET, "/permission")
                    .send()
                    .await
                    .map_err(|_| "Stakpak permission listing failed")?;
                let permissions = response
                    .error_for_status()
                    .map_err(|_| "Stakpak permission listing was rejected")?
                    .json::<Vec<Value>>()
                    .await
                    .map_err(|_| "invalid Stakpak permissions")?;
                if let Some(row) = permissions.iter().find(|row| row["session_id"] == session) {
                    if row["metadata"]["requested_channel"] != "desktop-acp"
                        || row["metadata"]["arguments"] != json!({"path": PROBE_PATH})
                    {
                        return Err("unexpected Stakpak tool approval request");
                    }
                    return row["id"]
                        .as_str()
                        .filter(|id| {
                            !id.is_empty()
                                && id
                                    .bytes()
                                    .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
                        })
                        .map(str::to_owned)
                        .ok_or("missing Stakpak permission ID");
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await
        .map_err(|_| "Stakpak read approval was not requested")??;
        let (status, approved) = gateway
            .request(Method::POST, &format!("/permission/{id}/reply"), json!({"reply":"once"}))
            .await;
        if (status, approved) != (StatusCode::OK, Value::Bool(true)) {
            return Err("Stakpak one-time read approval was rejected");
        }
        Ok(())
    };
    let (response, ()) = tokio::try_join!(send, approve)?;
    Ok(response)
}
