use std::{
    cell::Cell,
    collections::HashSet,
    marker::PhantomData,
    rc::Rc,
    sync::{Condvar, Mutex, OnceLock},
};

use anyhow::{Result, bail, ensure};
use vw_api_transport::id::TenantScope;

#[derive(Clone, PartialEq, Eq, Hash)]
enum Resource {
    Tenant(TenantScope),
    Executor(String),
}

type Locks = (Mutex<HashSet<Resource>>, Condvar);
fn locks() -> &'static Locks {
    static LOCKS: OnceLock<Locks> = OnceLock::new();
    LOCKS.get_or_init(|| (Mutex::new(HashSet::new()), Condvar::new()))
}

thread_local! {
    static IN_OPERATION: Cell<bool> = const { Cell::new(false) };
}

pub(super) struct ProfileWriteGuard {
    resources: [Resource; 2],
    _worker: PhantomData<Rc<()>>,
}

pub(super) fn lock(tenant: &TenantScope, executor: &str) -> Result<ProfileWriteGuard> {
    ensure!(!executor.trim().is_empty(), "empty profile executor identity");
    if IN_OPERATION.with(Cell::get) {
        bail!("nested project profile operation is not supported");
    }
    let resources = [Resource::Tenant(tenant.clone()), Resource::Executor(executor.to_owned())];
    let (held, released) = locks();
    let mut held = held.lock().map_err(|_| anyhow::anyhow!("profile lock unavailable"))?;
    while resources.iter().any(|key| held.contains(key)) {
        held = released.wait(held).map_err(|_| anyhow::anyhow!("profile lock unavailable"))?;
    }
    held.extend(resources.iter().cloned());
    IN_OPERATION.with(|active| active.set(true));
    Ok(ProfileWriteGuard { resources, _worker: PhantomData })
}

impl Drop for ProfileWriteGuard {
    fn drop(&mut self) {
        let (held, released) = locks();
        let mut held = held.lock().unwrap_or_else(|error| error.into_inner());
        for resource in &self.resources {
            held.remove(resource);
        }
        IN_OPERATION.with(|active| active.set(false));
        released.notify_all();
    }
}

#[derive(Clone)]
pub struct ProfileApplyOperation {
    lifecycle: app_operations::lifecycle::operations::Operation,
    domain: tokio::sync::watch::Sender<Option<vw_api_project_profiles::ProjectProfileCategory>>,
}

impl ProfileApplyOperation {
    pub fn new() -> Self {
        Self {
            lifecycle: app_operations::lifecycle::operations::Operation::new(),
            domain: tokio::sync::watch::Sender::new(None),
        }
    }

    pub fn lifecycle(&self) -> &app_operations::lifecycle::operations::Operation {
        &self.lifecycle
    }

    pub fn subscribe_domain(
        &self,
    ) -> tokio::sync::watch::Receiver<Option<vw_api_project_profiles::ProjectProfileCategory>> {
        self.domain.subscribe()
    }

    pub fn start<F>(&self, work: F) -> std::result::Result<(), String>
    where
        F: std::future::Future<Output = Result<app_project_profiles::apply::ApplyOutcome>>
            + Send + 'static,
    {
        use app_operations::lifecycle::operations::OperationFailure;
        use vw_api_project_profiles::ProjectProfileApplyStatus as Status;
        let domain = self.domain.clone();
        self.lifecycle.start_task(async move {
            let outcome = work.await;
            domain.send_replace(None);
            match outcome {
                Ok(outcome) => match outcome.result.status {
                    Status::Applied | Status::Uncaptured => Ok(()),
                    Status::Cancelled => Err(OperationFailure::Cancelled),
                    Status::Partial | Status::Failed => Err(OperationFailure::Failed),
                },
                Err(_) => Err(OperationFailure::Failed),
            }
        })
    }

    pub(super) fn boundary(
        &self,
        domain: Option<vw_api_project_profiles::ProjectProfileCategory>,
    ) -> bool {
        if self.lifecycle.is_cancelled() {
            return true;
        }
        self.domain.send_replace(domain);
        false
    }
}

impl Default for ProfileApplyOperation {
    fn default() -> Self {
        Self::new()
    }
}
