use crate::runtime_schema::config_helpers::read_codex_openai_api_key;
use crate::runtime_schema::config_validate::normalize_wire_api;
use crate::schema::workspace::resolve_config_dir_for_workspace;

pub use config_aggregate::*;

use anyhow::Result;

pub trait ConfigExt {
    fn load_or_init() -> impl std::future::Future<Output = Result<Config>> + Send;

    fn save(&self) -> impl std::future::Future<Output = Result<()>> + Send;

    fn validate(&self) -> Result<()>;

    fn apply_env_overrides(&mut self);
}

impl ConfigExt for Config {
    fn load_or_init() -> impl std::future::Future<Output = Result<Config>> + Send {
        crate::runtime_schema::config_load::load_or_init_config()
    }

    fn save(&self) -> impl std::future::Future<Output = Result<()>> + Send {
        crate::runtime_schema::config_save::save_config(self)
    }

    fn validate(&self) -> Result<()> {
        crate::runtime_schema::config_validate::validate_config(self)
    }

    fn apply_env_overrides(&mut self) {
        crate::runtime_schema::config_env::apply_env_overrides(self);
    }
}

pub fn apply_named_model_provider_profile(config: &mut Config) {
    crate::schema::config::apply_named_model_provider_profile(config, read_codex_openai_api_key, normalize_wire_api);
}
pub fn apply_workspace_override(config: &mut Config, workspace: &str) {
    crate::schema::config::apply_workspace_override(config, workspace, resolve_config_dir_for_workspace);
}
