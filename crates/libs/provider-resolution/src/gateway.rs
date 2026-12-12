use crate::State;
use provider_config_reader as config;
use std::collections::HashMap;

pub(crate) async fn load_state_impl(apply_enabled_filter: bool) -> State {
    let Ok(client) = config::gateway_client() else {
        return State { providers: HashMap::new() };
    };
    let client = gateway_model_provider::GatewayModelProviderClient::new(client.transport().clone());
    let Ok(response) = client.provider_list(None).await else {
        return State { providers: HashMap::new() };
    };

    let providers = response
        .all
        .into_iter()
        .filter_map(|mut provider| {
            if apply_enabled_filter {
                provider.models.retain(|_, model| model.status == "active");
            }
            if provider.models.is_empty() {
                return None;
            }
            Some((provider.id.clone(), provider))
        })
        .collect();

    State { providers }
}
