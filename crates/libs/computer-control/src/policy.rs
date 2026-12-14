use vw_api_computer_control::{ComputerControlTarget, ControlErrorCode, PermissionVersion};
use config_computer_control::{ComputerControlConfig, GrantDecision};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ControlFeature {
    NativeApps,
    LockedUse,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GrantScope {
    Application(String),
}

pub struct ComputerControlPolicy {
    config: ComputerControlConfig,
}

impl ComputerControlPolicy {
    pub fn new(config: ComputerControlConfig) -> Self {
        Self { config }
    }

    pub fn config(&self) -> &ComputerControlConfig {
        &self.config
    }

    pub fn version(&self) -> PermissionVersion {
        PermissionVersion(self.config.permission_version)
    }

    pub fn authorize(
        &self,
        local_user: &str,
        target: &ComputerControlTarget,
        locked: bool,
        version: PermissionVersion,
    ) -> Result<(), ControlErrorCode> {
        if version != self.version() {
            return Err(ControlErrorCode::StalePermission);
        }
        if !valid_identity(local_user) {
            return Err(ControlErrorCode::PermissionDenied);
        }
        let user = self.config.users.get(local_user).ok_or(ControlErrorCode::PermissionDenied)?;
        if locked && !user.locked_use {
            return Err(ControlErrorCode::PermissionDenied);
        }
        let allowed = match target {
            ComputerControlTarget::NativeApp { bundle_id, process_id } => {
                if !valid_bundle_id(bundle_id) || *process_id == 0 || excluded_native_app(bundle_id) {
                    false
                } else {
                    match user.applications.get(bundle_id) {
                        Some(GrantDecision::Deny) => false,
                        Some(GrantDecision::Allow) => true,
                        None => user.native_apps,
                    }
                }
            }
        };
        if allowed { Ok(()) } else { Err(ControlErrorCode::PermissionDenied) }
    }

    pub fn set_enabled(
        &mut self,
        local_user: &str,
        feature: ControlFeature,
        enabled: bool,
    ) -> Result<PermissionVersion, &'static str> {
        self.validate_edit(local_user)?;
        let user = self.config.users.entry(local_user.to_owned()).or_default();
        let setting = match feature {
            ControlFeature::NativeApps => &mut user.native_apps,
            ControlFeature::LockedUse => &mut user.locked_use,
        };
        *setting = enabled;
        self.config.permission_version += 1;
        Ok(self.version())
    }

    pub fn set_grant(
        &mut self,
        local_user: &str,
        scope: GrantScope,
        decision: Option<GrantDecision>,
    ) -> Result<PermissionVersion, &'static str> {
        self.validate_edit(local_user)?;
        let valid = match &scope {
            GrantScope::Application(id) => valid_bundle_id(id) && !excluded_native_app(id),
        };
        if !valid {
            return Err("invalid computer-control grant identity");
        }
        let user = self.config.users.entry(local_user.to_owned()).or_default();
        let (grants, key) = match scope {
            GrantScope::Application(id) => (&mut user.applications, id),
        };
        match decision {
            Some(decision) => {
                grants.insert(key, decision);
            }
            None => {
                grants.remove(&key);
            }
        }
        self.config.permission_version += 1;
        Ok(self.version())
    }

    fn validate_edit(&self, local_user: &str) -> Result<(), &'static str> {
        if !valid_identity(local_user) {
            return Err("invalid local user identity");
        }
        if self.config.permission_version == u64::MAX {
            return Err("computer-control permission version exhausted");
        }
        Ok(())
    }
}

fn valid_identity(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 256
        && !value.chars().any(char::is_control)
        && value.trim() == value
}

fn valid_bundle_id(value: &str) -> bool {
    value.len() <= 256
        && value.contains('.')
        && value.split('.').all(|part| {
            !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

fn excluded_native_app(bundle_id: &str) -> bool {
    bundle_id.eq_ignore_ascii_case("com.microsoft.Excel")
        || bundle_id.eq_ignore_ascii_case("com.microsoft.Word")
        || bundle_id.eq_ignore_ascii_case("com.google.Chrome")
        || bundle_id.to_ascii_lowercase().starts_with("com.google.chrome.")
}
