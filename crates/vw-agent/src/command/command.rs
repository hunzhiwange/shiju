use crate::app::agent::{config, project::instance, skill};
use std::sync::Arc;

pub use agent_commands::{ExecutedEvent, Info, Source, State, r#default, event, hints};

fn instance_state()
-> impl Fn() -> crate::app::agent::project::BoxFuture<Arc<State>> + Send + Sync + 'static {
    instance::state(
        "command",
        || async { load_state().await },
        None::<fn(Arc<State>) -> crate::app::agent::project::BoxFuture<()>>,
    )
}

pub async fn get(name: &str) -> Option<Info> {
    instance_state()().await.commands.get(name).cloned()
}

pub async fn list() -> Vec<Info> {
    instance_state()().await.commands.values().cloned().collect()
}

pub fn publish_executed(evt: ExecutedEvent) -> Result<(), serde_json::Error> {
    agent_commands::publish_executed(evt, instance::directory())
}

async fn load_state() -> State {
    let _cfg = config::get().await;
    let worktree = instance::worktree();
    let skills = skill::all().await.into_iter().map(|skill| agent_commands::SkillCommand {
        name: skill.name,
        description: skill.description,
        content: skill.content,
    });
    agent_commands::load_state(&worktree, skills)
}
