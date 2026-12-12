#[cfg(test)]
pub async fn load_gateway_providers() -> Result<std::collections::HashMap<String, Info>, String> {
    desktop_settings_providers::provider_tasks::load_gateway_providers(
        crate::app::config::gateway_client()?.endpoint().clone(),
        None,
    ).await
}


#[cfg(target_arch = "wasm32")]
#[allow(dead_code)]
pub fn wasm_save_task(
    tag: &'static str,
    future: impl std::future::Future<Output = Result<(), String>> + 'static,
) -> iced::Task<crate::app::Message> {
    crate::app::config::spawn_gateway_task(tag, future)
}

#[cfg(test)]
use model_types::Info;
