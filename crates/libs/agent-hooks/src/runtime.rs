use std::sync::{Arc, RwLock};

use anyhow::{Context, Result, bail};

use config_hooks::HooksConfig;

use super::HookRunner;
use super::builtin::{CommandAuditStore, CommandLoggerHook};

pub struct HookRuntimeCandidate {
    runner: Option<Arc<HookRunner>>,
}

#[derive(Clone)]
pub struct HookRuntime {
    runner: Arc<RwLock<Option<Arc<HookRunner>>>>,
    audit_store: CommandAuditStore,
}

impl HookRuntime {
    pub fn build(
        config: &HooksConfig,
        load_handlers: impl FnOnce() -> Result<Vec<Box<dyn super::HookHandler>>>,
        cleanup: Arc<dyn super::HookCleanup>,
    ) -> Result<Self> {
        let audit_store = CommandAuditStore::default();
        let candidate = build_candidate(config, audit_store.clone(), load_handlers, cleanup)?;
        Ok(Self { runner: Arc::new(RwLock::new(candidate.runner)), audit_store })
    }

    pub fn build_candidate(
        &self,
        config: &HooksConfig,
        load_handlers: impl FnOnce() -> Result<Vec<Box<dyn super::HookHandler>>>,
        cleanup: Arc<dyn super::HookCleanup>,
    ) -> Result<HookRuntimeCandidate> {
        build_candidate(config, self.audit_store.clone(), load_handlers, cleanup)
    }

    pub fn replace(&self, candidate: HookRuntimeCandidate) {
        *self.runner.write().unwrap_or_else(|error| error.into_inner()) = candidate.runner;
    }

    pub fn runner_snapshot(&self) -> Option<Arc<HookRunner>> {
        self.runner.read().unwrap_or_else(|error| error.into_inner()).clone()
    }

    pub fn audit_store(&self) -> CommandAuditStore {
        self.audit_store.clone()
    }
}

pub fn build_hook_runtime(
    config: &HooksConfig,
    load_handlers: impl FnOnce() -> Result<Vec<Box<dyn super::HookHandler>>>,
    cleanup: Arc<dyn super::HookCleanup>,
) -> Result<HookRuntime> {
    HookRuntime::build(config, load_handlers, cleanup)
}

fn build_candidate(
    config: &HooksConfig,
    audit_store: CommandAuditStore,
    load_handlers: impl FnOnce() -> Result<Vec<Box<dyn super::HookHandler>>>,
    cleanup: Arc<dyn super::HookCleanup>,
) -> Result<HookRuntimeCandidate> {
    if !config.enabled {
        if !config.required.is_empty() {
            bail!("required hooks are disabled");
        }
        return Ok(HookRuntimeCandidate { runner: None });
    }

    let mut runner = HookRunner::new();
    runner.set_cleanup(cleanup);
    let mut registered = std::collections::HashSet::new();
    if config.builtin.command_logger {
        runner.register(Box::new(CommandLoggerHook::with_store(audit_store)));
    }
    for handler in load_handlers().context("failed to build trusted plugin hooks")? {
        registered.insert(handler.name().to_owned());
        runner.register(handler);
    }
    for required in &config.required {
        if !registered.contains(required) {
            bail!("required hook is unavailable: {required}");
        }
    }

    Ok(HookRuntimeCandidate { runner: Some(Arc::new(runner)) })
}
