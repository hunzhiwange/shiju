use crate::provider::provider::Model;
use axum::http::StatusCode;
use model_protocols::ModelProtocol;
#[cfg(any(test, target_arch = "wasm32"))]
use provider_protocol_routes::RouteCapability;

pub(crate) fn configured_protocol(model: &Model) -> Result<ModelProtocol, StatusCode> {
    if super::responses::is_native(model) {
        return Ok(ModelProtocol::Responses);
    }
    configured_api_protocol(&model.api)
}

#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use model_transport::routing_selection::client_protocol;

#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use model_transport::routing_selection::select;

#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use model_transport::routing_selection::required;

#[cfg(all(not(test), not(target_arch = "wasm32")))]
pub(crate) use model_transport::routing_selection::configured_api_protocol;
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) use model_transport::routing_selection::{
    Execution, configured_api_protocol, default_authentication, relay_conversions, select_api,
};
