//! Native application provider records. Responses and errors never contain credentials.
#[cfg(test)]
use crate::{app_providers::AppProviderStore, global_database::GlobalDatabase};
use axum::{Router, extract::DefaultBodyLimit, routing::get};
#[cfg(test)]
use axum::{Extension, Json, extract::{Path, rejection::JsonRejection}, http::StatusCode, response::{IntoResponse, Response}};
#[cfg(test)]
use vw_api_app_identity::AppId;
#[cfg(test)]
use vw_api_transport::id::TenantScope;

pub(crate) fn router() -> Router {
    let policy = std::env::var_os("SHIJU_AGENT_APPS_ACCESS_FILE").map(std::path::PathBuf::from);
    let editor = editor_merge::Editor::new(policy.clone());
    let records = get(read)
        .put(save)
        .post(gateway_app_providers::create::create)
        .patch(update::update)
        .layer(DefaultBodyLimit::max(16 * 1024));
    Router::new()
        .merge(catalog::router())
        .merge(basic::router())
        .merge(paths::router())
        .merge(preview::router())
        .merge(editor.clone().router())
        .merge(snippets::router())
        .merge(claude::router())
        .merge(codex_catalog::router())
        .merge(gemini::router())
        .merge(grok::router())
        .merge(opencode::router())
        .merge(openclaw::router())
        .merge(hermes::router())
        .merge(pi::router())
        .merge(omp::router())
        .merge(mcode::router())
        .merge(kimi::router())
        .merge(dsh::router())
        .merge(agy::router())
        .merge(import::router())
        .merge(operations::router_with_editor(policy, editor))
        .merge(claude_desktop::router())
        .merge(delete::router())
        .merge(duplicate::router())
        .merge(presentation::router())
        .merge(endpoints::router())
        .merge(request_options::router())
        .merge(icons::router())
        .merge(universal::router())
        .merge(universal_sync::router())
        .route("/app-providers/{app}/{id}", records)
}
#[cfg(any(test, target_arch = "wasm32"))]
use gateway_app_providers::{error, store};

use gateway_app_providers::{read, save};

#[cfg(test)]
#[path = "app_providers/catalog_tests.rs"]
mod catalog_tests;

mod catalog;

mod update;
#[cfg(test)]
#[path = "../../../../../libs/gateway-app-providers/src/host_tests/update_tests.rs"]
mod update_tests;

mod delete;
#[cfg(all(test, target_os = "macos"))]
#[path = "app_providers/delete_tests.rs"]
mod delete_tests;

#[path = "app_providers/duplicate.rs"]
mod duplicate;
#[cfg(test)]
#[path = "../../../../../libs/gateway-app-providers/src/host_tests/duplicate_tests.rs"]
mod duplicate_tests;

#[path = "app_providers/presentation.rs"]
mod presentation;
#[cfg(test)]
#[path = "../../../../../libs/gateway-app-providers/src/host_tests/presentation_tests.rs"]
mod presentation_tests;

#[path = "app_providers/endpoints.rs"]
mod endpoints;
#[cfg(test)]
#[path = "../../../../../libs/gateway-app-providers/src/host_tests/endpoints_tests.rs"]
mod endpoints_tests;

#[path = "app_providers/icons.rs"]
mod icons;
#[cfg(test)]
#[path = "../../../../../libs/gateway-app-providers/src/host_tests/icons_tests.rs"]
mod icons_tests;

mod universal;
#[cfg(test)]
#[path = "../../../../../libs/gateway-app-providers/src/host_tests/universal_tests.rs"]
mod universal_tests;

mod universal_sync;
#[cfg(test)]
#[path = "../../../../../libs/gateway-app-providers/src/host_tests/universal_sync_tests.rs"]
mod universal_sync_tests;

#[path = "app_providers/paths.rs"]
mod paths;
#[cfg(test)]
#[path = "../../../../../libs/gateway-app-providers/src/host_tests/paths_tests.rs"]
mod paths_tests;

mod preview;
#[cfg(test)]
#[path = "../../../../../libs/gateway-app-providers/src/host_tests/preview_tests.rs"]
mod preview_tests;

#[cfg(test)]
#[path = "../../../../../libs/gateway-app-providers/src/host_tests/validation_tests.rs"]
mod validation_tests;

mod editor_merge;
#[cfg(all(test, target_os = "macos"))]
#[path = "../../../../../libs/gateway-app-providers/src/host_tests/editor_merge_tests.rs"]
mod editor_merge_tests;

#[path = "app_providers/snippets.rs"]
mod snippets;
#[cfg(all(test, target_os = "macos"))]
#[path = "../../../../../libs/gateway-app-providers/src/host_tests/snippets_tests.rs"]
mod snippets_tests;

pub(super) mod claude;
#[cfg(all(test, target_os = "macos"))]
mod claude_tests;

pub(super) mod codex_catalog;

mod gemini;
#[cfg(all(test, target_os = "macos"))]
#[path = "../../../../../libs/gateway-app-providers/src/host_tests/gemini_tests.rs"]
mod gemini_tests;

mod claude_desktop;
mod grok;
#[cfg(all(test, target_os = "macos"))]
#[path = "../../../../../libs/gateway-app-providers/src/host_tests/grok_tests.rs"]
mod grok_tests;


mod hermes;
#[cfg(all(test, target_os = "macos"))]
#[path = "../../../../../libs/gateway-app-providers/src/host_tests/hermes_tests.rs"]
mod hermes_tests;
mod openclaw;
#[cfg(all(test, target_os = "macos"))]
#[path = "../../../../../libs/gateway-app-providers/src/host_tests/openclaw_tests.rs"]
mod openclaw_tests;
mod opencode;
#[cfg(all(test, target_os = "macos"))]
#[path = "../../../../../libs/gateway-app-providers/src/host_tests/opencode_tests.rs"]
mod opencode_tests;

#[cfg(all(test, target_os = "macos"))]
#[path = "aggregation_pi_tests.rs"]
mod aggregation_pi_tests;
mod pi;
#[cfg(all(test, target_os = "macos"))]
#[path = "../../../../../libs/gateway-app-providers/src/host_tests/pi_tests.rs"]
mod pi_tests;

pub(super) mod omp;
#[cfg(all(test, target_os = "macos"))]
#[path = "../../../../../libs/gateway-app-providers/src/host_tests/omp_tests.rs"]
mod omp_tests;

mod mcode;
#[cfg(all(test, target_os = "macos"))]
#[path = "../../../../../libs/gateway-app-providers/src/host_tests/mcode_tests.rs"]
mod mcode_tests;

mod kimi;
#[cfg(all(test, target_os = "macos"))]
#[path = "../../../../../libs/gateway-app-providers/src/host_tests/kimi_tests.rs"]
mod kimi_tests;

mod dsh;
#[cfg(all(test, target_os = "macos"))]
#[path = "../../../../../libs/gateway-app-providers/src/host_tests/dsh_tests.rs"]
mod dsh_tests;

pub(super) mod agy;

mod import;
#[cfg(all(test, target_os = "macos"))]
#[path = "../../../../../libs/gateway-app-providers/src/host_tests/import_tests.rs"]
mod import_tests;



pub(super) mod operations;
#[cfg(all(test, target_os = "macos"))]
#[path = "../../../../../libs/gateway-app-providers/src/host_tests/operations_tests.rs"]
mod operations_tests;

#[cfg(all(test, target_os = "macos"))]
mod api_security_tests;

mod basic;

mod request_options;
#[cfg(all(test, target_os = "macos"))]
#[path = "../../../../../libs/gateway-app-providers/src/host_tests/request_options_tests.rs"]
mod request_options_tests;
