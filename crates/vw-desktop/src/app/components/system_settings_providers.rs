//! 服务提供商设置页及其配置弹窗的导出入口。

pub mod catalog;
pub mod connect;
pub mod connected;
pub mod custom_model_modal;
pub mod custom_provider;

#[cfg(test)]
mod custom_provider_tests;
#[cfg(test)]
#[path = "system_settings_providers_ui_refresh_08_tests.rs"]
mod ui_refresh_08_tests;
