use agent_scheduler_core as scheduler;
use agent_snapshot::cleanup;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

pub fn init(worktree: impl AsRef<Path>) {
    let worktree = worktree.as_ref().to_path_buf();
    let instance = worktree.to_string_lossy().to_string();

    let run: scheduler::RunFn = Arc::new(move || {
        let worktree = worktree.clone();
        Box::pin(async move {
            tokio::task::spawn_blocking(move || cleanup(&worktree))
                .await
                .map_err(|e| e.to_string())?
                .map_err(|e| e.to_string())?;
            Ok(())
        })
    });

    scheduler::register(scheduler::Task {
        id: "snapshot.cleanup".to_string(),
        interval: Duration::from_secs(60 * 60),
        run,
        scope: scheduler::Scope::Instance(instance),
    });
}
