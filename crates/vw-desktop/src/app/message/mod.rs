pub mod account;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod agent_apps_auth;
pub(crate) mod agent_apps_diagnostics;
pub mod chat;
pub mod editor;
pub mod gateway_health;
pub mod git;
pub mod knowledge_tool;
pub mod notification;
pub mod preview;
pub mod project;
pub(crate) mod project_worktrees;
pub mod search;
pub mod settings;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod shiju_apps;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod skill_hub;
pub mod task_board;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod task_quick_actions;
pub mod terminal;
pub mod view;

pub fn after(
    duration: std::time::Duration,
    message: crate::app::Message,
) -> iced::Task<crate::app::Message> {
    iced::Task::perform(sleep(duration), move |_| message)
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn write_native_clipboard(text: String) -> iced::Task<Result<(), String>> {
    iced::Task::future(async move {
        arboard::Clipboard::new()
            .and_then(|mut clipboard| clipboard.set_text(text))
            .map_err(|_| "系统剪贴板不可用或访问被拒绝".to_string())
    })
}

pub async fn spawn_blocking_opt<F, T>(f: F) -> Option<T>
where
    F: FnOnce() -> Option<T> + Send + 'static,
    T: Send + 'static,
{
    #[cfg(target_arch = "wasm32")]
    {
        f()
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        tokio::task::spawn_blocking(f).await.unwrap_or(None)
    }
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


pub use crate::app::views::workflow_manager::WorkflowManagerMessage;
pub(crate) use account::AccountMessage;
pub use chat::ChatMessage;
pub use editor::EditorMessage;
pub use git::GitMessage;
pub use knowledge_tool::KnowledgeToolMessage;
pub use notification::NotificationMessage;
pub use preview::PreviewMessage;
pub use project::ProjectMessage;
pub use search::SearchMessage;
pub(crate) use settings::{GeneralSettingsMessage, SettingsMessage};
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use shiju_apps::ShijuAppsMessage;
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use skill_hub::SkillHubMessage;
pub use task_board::TaskBoardMessage;
pub use terminal::TerminalMessage;
pub use view::ViewMessage;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;

#[cfg(test)]
#[path = "editor_tests.rs"]
mod editor_tests;


#[cfg(all(test, not(target_arch = "wasm32")))]
#[path = "skill_hub_tests.rs"]
mod skill_hub_tests;

pub(crate) mod app_providers;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod voice_draft;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod voice;

#[cfg(not(target_arch = "wasm32"))]
pub(crate) mod voice_recordings;

#[cfg(not(target_arch = "wasm32"))]
mod voice_hotkeys;

pub(crate) mod project_profiles;
