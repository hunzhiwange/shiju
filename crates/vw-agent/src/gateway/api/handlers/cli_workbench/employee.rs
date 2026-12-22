use axum::{
    Extension,
    extract::{ConnectInfo, FromRequestParts},
    http::{HeaderMap, request::Parts},
};
use gateway_shiju_account::SHIJU_CREDENTIAL_HEADER;
use std::net::SocketAddr;

use super::super::session::employee_account;
use super::*;

pub(super) struct AcpSession {
    pub(super) options: CliWorkbenchAcpOptions,
    pub(super) employee_scope: Option<String>,
}

impl Session {
    pub(super) fn employee_scope(&self) -> Option<&str> {
        self.acp.as_ref()?.employee_scope.as_deref()
    }

    pub(super) fn visible_to(&self, account: Option<&str>) -> bool {
        self.employee_scope().is_none_or(|bound| Some(bound) == account)
    }
}

#[derive(Default)]
pub(super) struct EmployeeRequest(Option<HeaderMap>);

impl<S: Send + Sync> FromRequestParts<S> for EmployeeRequest {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Self::Rejection> {
        let local = parts.extensions.get::<employee_account::LocalEmployeeGateway>().copied();
        let peer = parts.extensions.get::<ConnectInfo<SocketAddr>>().copied();
        let allowed = parts.headers.contains_key(SHIJU_CREDENTIAL_HEADER)
            && employee_account::allowed(local.map(Extension), peer.map(Extension), &parts.headers);
        Ok(Self(allowed.then(|| {
            let mut headers = HeaderMap::new();
            for value in parts.headers.get_all(SHIJU_CREDENTIAL_HEADER) {
                let mut value = value.clone();
                value.set_sensitive(true);
                headers.append(SHIJU_CREDENTIAL_HEADER, value);
            }
            headers
        })))
    }
}

impl EmployeeRequest {
    pub(super) fn active_scope(&self, tenant: &TenantScope) -> Option<String> {
        employee_account::active_scope(tenant, self.0.as_ref()?)
    }

    pub(super) async fn authorize(
        &self,
        tenant: &TenantScope,
    ) -> Result<EmployeeAuthorization, WorkbenchError> {
        let headers = self.0.as_ref().ok_or_else(unauthorized)?;
        Host::authorize_employee(tenant, headers).await.map_err(|failure| {
            if failure.status.is_server_error() { unavailable() } else { unauthorized() }
        })
    }
}

pub(super) fn unauthorized() -> WorkbenchError {
    error(StatusCode::UNAUTHORIZED, ErrorCode::Unauthorized, "employee account required")
}

#[cfg(all(test, unix))]
#[path = "employee_activity_tests.rs"]
mod employee_activity_tests;
