use agent_config::runtime as config;
use crate::host as instance;
use agent_log as log;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::sync::LazyLock;
use std::sync::{Arc, Mutex};

pub(super) static LOGGER: LazyLock<log::Logger> = LazyLock::new(|| {
    log::create(Some({
        let mut m = Map::new();
        m.insert("service".to_string(), Value::String("format".to_string()));
        m
    }))
});

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FormatterStatus {
    pub name: String,
    pub extensions: Vec<String>,
    pub enabled: bool,
}

#[derive(Debug, Clone)]
pub(super) struct FormatterInfo {
    pub(super) name: String,
    pub(super) command: Vec<String>,
    pub(super) environment: HashMap<String, String>,
    pub(super) extensions: Vec<String>,
    pub(super) enabled: EnabledCheck,
}

#[derive(Debug, Clone)]
pub(super) enum EnabledCheck {
    #[cfg(test)]
    Always,
    Which(&'static str),
    #[cfg(test)]
    FileUpAny(&'static [&'static str]),
    Prettier,
    Oxfmt,
    Biome,
    ClangFormat,
    Ruff,
    UvFormat,
    Pint,
    Ocamlformat,
    RLangAir,
}

#[derive(Debug, Default)]
pub struct State {
    pub(super) enabled: Mutex<HashMap<String, bool>>,
    pub(super) formatters: HashMap<String, FormatterInfo>,
}

pub(super) fn instance_state()
-> impl Fn() -> crate::host::BoxFuture<Arc<State>> + Send + Sync + 'static {
    || instance::state()
}

pub(crate) async fn load_state() -> State {
    let _cfg = config::get().await;
    let formatters = super::builtins::builtin_formatters();

    State { enabled: Mutex::new(HashMap::new()), formatters }
}

impl State {
    pub async fn load() -> Self {
        load_state().await
    }
}
