pub mod catalog;
pub mod local;
pub mod lifecycle;
pub mod presentation;
pub mod list;
pub mod details;
use vw_api_app_identity::AppId;
use vw_api_app_operations::AppActionPreviewRequest;
#[derive(Clone, Debug)]
pub enum Action {
    Preview(AppActionPreviewRequest), LifecycleClose, LifecycleConfirm, LifecycleRefresh, LifecycleCancel,
    Download,
}
pub struct ViewState<'a> {
    pub rows: &'a [catalog::CatalogRow],
    pub lifecycle: &'a lifecycle::LifecycleState,
    pub host: &'a str, pub loading: bool,
    pub expanded: Option<AppId>,
}
pub mod lifecycle_view;
#[cfg(test)]
mod catalog_tests;
#[cfg(test)]
mod lifecycle_tests;
#[cfg(test)]
mod presentation_tests;
pub mod uninstall;

pub mod lifecycle_update;

#[cfg(test)]
mod desktop_integration_20_tests;


pub mod catalog_update;
