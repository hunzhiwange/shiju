use vw_api_external_session::{ExternalSessionErrorCode, ExternalSessionIdentity};
use super::source::ValidatedSource;
pub use app_session_core::identity::*;

pub fn native_resume_identity<'a>(
    source: &'a ValidatedSource,
    requested: &ExternalSessionIdentity,
) -> Result<&'a ExternalSessionIdentity, ExternalSessionErrorCode> {
    validate_identity(requested)?;
    if source.identity() != requested {
        return Err(ExternalSessionErrorCode::Forbidden);
    }
    Ok(source.identity())
}
