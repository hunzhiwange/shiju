use crate::runtime_state::ChannelRuntimeContext;
use crate::config::runtime_defaults_snapshot;
use crate::routing::ChannelRouteSelection;
use agent_provider::provider;
use anyhow::Result;
#[cfg(not(target_arch = "wasm32"))]
use crate::blocking::block_on_future;

#[cfg(not(target_arch = "wasm32"))]
pub fn available_provider_ids() -> Result<Vec<String>, provider::CatalogError> {
    block_on_future(crate::routing::available_provider_ids())
}

#[cfg(target_arch = "wasm32")]
pub fn available_provider_ids() -> Result<Vec<String>, provider::CatalogError> { Ok(Vec::new()) }

#[cfg(not(target_arch = "wasm32"))]
pub fn resolve_provider_alias(name: &str) -> Result<Option<String>, provider::CatalogError> {
    block_on_future(crate::routing::resolve_provider_alias(name))
}

pub fn default_route_selection(ctx: &ChannelRuntimeContext) -> ChannelRouteSelection {
    crate::routing::default_route_selection(runtime_defaults_snapshot(ctx))
}

pub use crate::routing::get_route_selection;

pub fn classify_message_route(ctx: &ChannelRuntimeContext, message: &str) -> Option<ChannelRouteSelection> {
    crate::routing::classify_message_route(&ctx.query_classification, &ctx.model_routes, message)
}

pub fn set_route_selection(ctx: &ChannelRuntimeContext, sender_key: &str, next: ChannelRouteSelection) {
    crate::routing::set_route_selection(&ctx.route_overrides, default_route_selection(ctx), sender_key, next)
}

pub use crate::routing::load_cached_model_preview;

pub use crate::routing::build_models_help_response;


#[cfg(target_arch = "wasm32")]
pub fn resolve_provider_alias(_name: &str) -> Result<Option<String>, provider::CatalogError> { Ok(None) }
