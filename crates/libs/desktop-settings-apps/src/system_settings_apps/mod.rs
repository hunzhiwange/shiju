pub mod catalog;
pub mod local;
pub mod launch;
pub mod launch_view;
pub mod preferences;
pub mod preferences_view;
pub mod lifecycle;
pub mod presentation;
pub mod list;
pub mod details;
use vw_api_app_identity::{AppId, AppInstallationId};
use vw_api_app_operations::AppActionPreviewRequest;
#[derive(Clone, Debug)]
pub enum Action {
    RefreshObservation(AppId),
    PreferencesOpen, LaunchOpen(AppId, AppInstallationId),
    Preview(AppActionPreviewRequest), LifecycleClose, LifecycleConfirm, LifecycleRefresh, LifecycleCancel,
    Providers(AppId), Download,
}
pub struct ViewState<'a> {
    pub rows: &'a [catalog::CatalogRow], pub preferences: &'a preferences::PreferencesState,
    pub lifecycle: &'a lifecycle::LifecycleState,
    pub host: &'a str, pub loading: bool,
    pub expanded: Option<AppId>,
}
pub mod lifecycle_view;
#[cfg(test)]
mod catalog_tests;
#[cfg(test)]
mod launch_tests;
#[cfg(test)]
mod preferences_tests;
#[cfg(test)]
mod lifecycle_tests;
#[cfg(test)]
mod presentation_tests;
pub mod uninstall;

pub mod lifecycle_update;
pub mod catalog_requests;

#[cfg(test)]
mod desktop_integration_20_tests;

#[cfg(test)]
mod desktop_integration_26_tests;

pub mod catalog_update;
