use gateway_desktop_settings::GatewayDesktopSettingsClient;
use serde_json::{Value, json};
use std::{
    io::Write,
    process::ChildStdin,
    sync::{Arc, Mutex},
};
use vw_gateway_client::GatewayClient;

pub type Gateway = fn() -> Result<GatewayClient, String>;

// The helper has no gateway token and can only read or replace a sealed entry for one site.
pub(crate) fn start(
    provider: Option<Gateway>,
    input: Arc<Mutex<ChildStdin>>,
) -> Option<std::sync::mpsc::SyncSender<String>> {
    let provider = provider?;
    let client = provider().ok()?;
    let scope = identity(&client);
    let (tx, rx) = std::sync::mpsc::sync_channel::<String>(8);
    std::thread::Builder::new()
        .name("browser-vault".into())
        .spawn(move || {
            let Ok(runtime) = tokio::runtime::Builder::new_current_thread().enable_all().build()
            else {
                return;
            };
            for request in rx {
                let Ok(request) = serde_json::from_str::<Value>(&request) else { continue };
                let Some(id) = request["id"].as_u64() else { continue };
                let result = runtime.block_on(async {
                    tokio::time::timeout(
                        std::time::Duration::from_secs(8),
                        handle(provider, &scope, &request),
                    )
                    .await
                    .ok()
                    .flatten()
                });
                let result =
                    result.filter(|_| provider().is_ok_and(|client| identity(&client) == scope));
                let response = json!({"id":id,"result":result});
                let Ok(mut pipe) = input.lock() else { break };
                if writeln!(pipe, "browser-vault {response}").and_then(|_| pipe.flush()).is_err() {
                    break;
                }
            }
        })
        .ok()?;
    Some(tx)
}

fn identity(client: &GatewayClient) -> String {
    let ep = client.endpoint();
    json!([
        ep.base_url(),
        ep.tenant_scope().platform_id().as_ref(),
        ep.tenant_scope().company_id().as_ref(),
        ep.user_id().as_ref()
    ])
    .to_string()
}

async fn handle(provider: Gateway, scope: &str, request: &Value) -> Option<Value> {
    let client = provider().ok()?;
    if identity(&client) != scope {
        return None;
    }
    let site = request["site"].as_str()?;
    let url = reqwest::Url::parse(site).ok()?;
    if url.scheme() != "https" || url.origin().ascii_serialization() != site {
        return None;
    }
    let gateway = GatewayDesktopSettingsClient::new(client.transport().clone());
    let mut data = gateway.browser_data().await.ok()?;
    if !request["blob"].is_null() {
        if !data.offer_save || request["revision"].as_u64()? != data.revision {
            return None;
        }
        let blob = serde_json::from_value(request["blob"].clone()).ok()?;
        data.logins.insert(site.to_owned(), blob);
        return gateway.save_browser_data(&data).await.ok()?.then_some(json!(true));
    }
    Some(
        json!({"scope":scope,"revision":data.revision,"offer":data.offer_save,"fill":data.autofill,"blob":data.logins.get(site)}),
    )
}
