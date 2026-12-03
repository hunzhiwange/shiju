//! Session skill leases and revocation state shared by native execution and ACP.
use crate::{Skill, session_mounts::SessionSkillView};
use acp_types::SessionSkillMount;
use anyhow::{Result, ensure};
use std::{path::Path, sync::Arc};

/// Audited skill directories owned by one inbound session and retained across tool rounds.
#[derive(Clone, Default)]
pub struct SessionSkillSources {
    view: Option<Arc<SessionSkillView>>,
    runtime_tenant: Option<Arc<str>>,
    mounts: Arc<Vec<SessionSkillMount>>,
    revoked: Arc<std::sync::atomic::AtomicBool>,
}
impl std::fmt::Debug for SessionSkillSources {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SessionSkillSources").field("count", &self.mounts.len()).finish()
    }
}
impl SessionSkillSources {
    pub fn new(view: SessionSkillView, mounts: Vec<SessionSkillMount>) -> Self {
        Self { view: Some(Arc::new(view)), runtime_tenant: None, mounts: Arc::new(mounts), revoked: Default::default() }
    }
    /// Runtime owner includes the authenticated user without changing persisted fingerprints.
    pub fn with_runtime_tenant(mut self, tenant: String) -> Self {
        self.runtime_tenant = Some(tenant.into());
        self
    }

    pub fn scoped_read_path(
        &self, tenant: &str, session: &str, workspace: &Path, path: &Path,
    ) -> Option<std::path::PathBuf> {
        let view = self.view.as_ref()?;
        let binding = view.binding();
        if self.runtime_tenant.as_deref() != Some(tenant)
            || binding.session != session
            || workspace.canonicalize().ok().as_ref() != Some(&binding.project)
        {
            return None;
        }
        self.validate().ok()?;
        view.resolve_read_file(path)
    }
    pub fn revoke(&self) {
        self.revoked.store(true, std::sync::atomic::Ordering::Release);
    }
    pub fn validate(&self) -> Result<()> {
        ensure!(
            !self.revoked.load(std::sync::atomic::Ordering::Acquire),
            "session skill mounts revoked"
        );
        if let Some(view) = &self.view {
            view.validate()?;
        }
        Ok(())
    }
    pub fn extend(
        &self,
        skills: Vec<Skill>,
        security: &config_skills::SkillSecurityConfig,
        full: bool,
    ) -> Result<Vec<Skill>> {
        crate::catalog::extend_session_skills(self, skills, security, full)
    }
    pub fn allows_read(&self, path: &Path) -> bool {
        if self.validate().is_err() {
            return false;
        }
        #[cfg(windows)]
        {
            self.view.as_ref().is_some_and(|view| view.contains_projected_file(path))
        }
        #[cfg(not(windows))]
        {
            path.canonicalize().ok().is_some_and(|path| {
                self.mounts.iter().any(|mount| {
                    Path::new(&mount.path)
                        .canonicalize()
                        .ok()
                        .is_some_and(|root| path.starts_with(root))
                })
            })
        }
    }
    pub fn fingerprint(&self) -> Option<&str> {
        self.view.as_ref().map(|view| view.fingerprint())
    }
    pub fn mounts(&self) -> &[SessionSkillMount] {
        &self.mounts
    }
}

impl crate::catalog::SessionSkillInventory for SessionSkillSources {
    fn validate(&self) -> Result<()> {
        SessionSkillSources::validate(self)
    }

    fn view(&self) -> Option<&SessionSkillView> {
        self.view.as_deref()
    }

    fn mounts(&self) -> &[SessionSkillMount] {
        &self.mounts
    }
}
