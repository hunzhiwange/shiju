use agent_client_protocol::{PermissionOptionKind, RequestPermissionRequest};

pub fn transient_request(request: &RequestPermissionRequest) -> RequestPermissionRequest {
    let mut request = request.clone();
    request.options.retain(|option| option.kind != PermissionOptionKind::AllowAlways);
    request
}
