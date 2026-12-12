pub mod state;
pub mod message {
    pub mod knowledge_tool;
    pub mod skill_hub;
    pub mod connectors;
    pub mod knowledge;
    pub mod public;
    mod public_gateway;
    #[cfg(test)]
    mod connectors_tests;
    mod skill_boundary;
    pub use skill_boundary::*;
}
pub type GatewayFactory = fn() -> Result<gateway_http::GatewayTransport, String>;

pub struct KnowledgeUpdate<'a> {
    pub knowledge: &'a mut state::KnowledgeUiState,
    pub gateway: GatewayFactory,
    pub dropped_paths: Vec<String>,
    pub feedback: Option<(bool, String, desktop_i18n::format::Message)>,
}
#[derive(Debug, Clone)]
pub enum Event { Knowledge(message::knowledge_tool::KnowledgeToolMessage) }
fn after(duration: std::time::Duration, message: Event) -> iced::Task<Event> {
    iced::Task::perform(sleep(duration), move |_| message)
}
async fn sleep(duration: std::time::Duration) {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::{JsCast, JsValue, closure::Closure};

        let millis = duration.as_millis().min(i32::MAX as u128) as i32;

        let Some(window) = web_sys::window() else {
            return;
        };

        let promise = js_sys::Promise::new(&mut |resolve, _reject| {
            let Ok(resolve) = resolve.dyn_into::<js_sys::Function>() else {
                return;
            };

            let cb = Closure::once(move || {
                let _ = resolve.call0(&JsValue::NULL);
            });

            let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(
                cb.as_ref().unchecked_ref(),
                millis,
            );

            cb.forget();
        });

        let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        tokio::time::sleep(duration).await;
    }
}

pub mod skill_operations;

pub mod views;

#[cfg(test)]
mod desktop_split_13_tests;

#[cfg(test)]
mod host_module_39_locale_tests;
