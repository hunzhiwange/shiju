use std::path::{Component, Path};
use vw_api_external_session::{ExternalSessionErrorCode, ExternalSessionIdentity, SessionSource};
use vw_api_transport::SessionId;


#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AcpDisplayId(pub String);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionDisplayLinks {
    pub shiju_session_id: Option<SessionId>,
    pub acp_session_id: Option<AcpDisplayId>,
}

pub fn validate_identity(identity: &ExternalSessionIdentity) -> Result<(), ExternalSessionErrorCode> {
    if [&identity.target_host, &identity.instance_id, &identity.session_id.0]
        .into_iter().any(|value| value.trim().is_empty() || value.contains('\0'))
    {
        return Err(ExternalSessionErrorCode::InvalidInput);
    }
    let relative = match &identity.source {
        SessionSource::File { relative_path } => relative_path,
        SessionSource::Sqlite { database, record_id } => {
            if record_id != &identity.session_id.0 {
                return Err(ExternalSessionErrorCode::InvalidInput);
            }
            database
        }
    };
    if relative.is_empty() || relative.contains('\0')
        || Path::new(relative).components().any(|part| !matches!(part, Component::Normal(_)))
    {
        return Err(ExternalSessionErrorCode::InvalidInput);
    }
    Ok(())
}
