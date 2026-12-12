use vw_api_project_profiles::{
        ProjectProfileCategory, ProjectProfileItemResult, ProjectProfileItemStatus,
        ProjectProfilePayload,
    };
use vw_api_app_provider_environment::mode_state::ProviderModeStatus;

use super::snapshot::SnapshotScope;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderApplyFailure {
    Missing,
    Denied,
    Unsupported,
    Unavailable,
    Conflict,
    Cancelled,
    InvalidReference,
    PublicationPending,
}

impl ProviderApplyFailure {
    fn result(self, id: &str) -> ProjectProfileItemResult {
        use ProjectProfileItemStatus as Status;
        let (status, reason) = match self {
            Self::Missing => (Status::Missing, "provider_missing"),
            Self::Denied => (Status::Denied, "provider_denied"),
            Self::Unsupported => (Status::Unsupported, "provider_unsupported"),
            Self::Unavailable => (Status::Failed, "provider_unavailable"),
            Self::Conflict => (Status::Conflict, "provider_conflict"),
            Self::Cancelled => (Status::Cancelled, "provider_cancelled"),
            Self::InvalidReference => (Status::Failed, "provider_invalid_reference"),
            Self::PublicationPending => (Status::Failed, "provider_publication_pending"),
        };
        ProjectProfileItemResult {
            category: ProjectProfileCategory::Provider,
            reference_id: Some(id.to_owned()),
            status,
            reason_code: Some(reason.to_owned()),
        }
    }
}

pub fn apply_provider<R, W>(
    scope: &SnapshotScope<'_>,
    target: &ProjectProfilePayload,
    read: R,
    switch: W,
) -> Option<ProjectProfileItemResult>
where
    R: FnOnce(&SnapshotScope<'_>, &str) -> Result<ProviderModeStatus, ProviderApplyFailure>,
    W: FnOnce(
        &SnapshotScope<'_>,
        &str,
        &ProviderModeStatus,
    ) -> Result<ProviderModeStatus, ProviderApplyFailure>,
{
    let id = target.providers.get(scope.group).as_deref()?;
    let apply = || {
        if scope.target_host_id.trim().is_empty() {
            return Err(ProviderApplyFailure::Denied);
        }
        app_provider_validation::validate_identity(id)
            .map_err(|_| ProviderApplyFailure::InvalidReference)?;
        let before = read(scope, id)?;
        if before.in_use_provider.as_deref() == Some(id) {
            return Ok(());
        }
        let after = switch(scope, id, &before)?;
        if after.in_use_provider.as_deref() != Some(id) {
            return Err(ProviderApplyFailure::Conflict);
        }
        Ok(())
    };
    Some(match apply() {
        Ok(()) => ProjectProfileItemResult {
            category: ProjectProfileCategory::Provider,
            reference_id: Some(id.to_owned()),
            status: ProjectProfileItemStatus::Succeeded,
            reason_code: None,
        },
        Err(reason) => reason.result(id),
    })
}
