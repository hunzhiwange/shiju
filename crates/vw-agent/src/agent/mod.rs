//! 代理定义与运行时的宿主组合。
//!
//! 内置代理：
//! - `main`：唯一交互执行代理
//! - `researcher`、`coder`、`reviewer`、`explore`：专业委托代理

#[allow(clippy::module_inception)]
pub mod agent;
pub use agent_config::catalog;
#[cfg(test)]
use agent_config::catalog::load_agent_configs;
pub use agent_loop::classifier;
pub use agent_loop::defaults;
pub use agent_loop::dispatcher;
pub mod loop_;
pub use agent_loop::memory_loader;
pub mod prompt;

#[cfg(test)]
#[path = "../../../libs/agent-loop/src/tests/agent_host_suite/mod.rs"]
mod tests;

#[cfg(not(target_arch = "wasm32"))]
pub use agent::run;
#[allow(unused_imports)]
pub use agent::{Agent, AgentBuilder};
#[allow(unused_imports)]
pub use loop_::process_message;

pub use agent_loop::definitions::{Info, generate_prompt, init, resolve_model_ref};

struct DefinitionHost;

#[async_trait::async_trait]
impl agent_loop::definitions::DefinitionHost for DefinitionHost {
    async fn agent_configs() -> Result<std::collections::HashMap<String, config_agent::DelegateAgentConfig>, String> {
        Ok(crate::config::get_current().await.map_err(|error| error.to_string())?.agents.clone())
    }

    async fn app_config() -> Result<serde_json::Value, String> {
        let tenant = crate::session::ui_store::current_tenant_scope();
        tokio::task::spawn_blocking(move || crate::session::ui_config::load_app_config_result(&tenant))
            .await.map_err(|error| error.to_string())?
            .map_err(|error| error.to_string())
    }

    async fn skill_dirs() -> Vec<String> {
        crate::skill::dirs().await
    }

    fn data_dir() -> std::path::PathBuf {
        crate::global::paths().data.clone()
    }
}

pub async fn get(name: &str) -> Option<config_agent::DelegateAgentConfig> {
    agent_loop::definitions::get::<DefinitionHost>(name).await
}

pub async fn default_agent() -> Result<String, String> {
    agent_loop::definitions::default_agent::<DefinitionHost>().await
}

pub async fn list() -> Vec<Info> {
    agent_loop::definitions::list::<DefinitionHost>().await
}

pub async fn permission_rules(name: &str) -> Option<permission_runtime::next::Ruleset> {
    agent_loop::definitions::permission_rules::<DefinitionHost>(name).await
}

pub(crate) async fn native_permission_ceiling(name: &str) -> Result<permission_runtime::next::Ruleset, String> {
    agent_loop::definitions::native_permission_ceiling::<DefinitionHost>(name).await
}
