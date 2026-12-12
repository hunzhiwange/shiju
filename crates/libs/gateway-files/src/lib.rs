mod file_api;
mod replace;
pub use replace::ReplaceFailure;
pub use file_api::{DirectoryFileReadResponse, DirectoryFileWriteResponse, DirectoryTextMatch};

#[derive(Debug, Clone)]
pub struct GatewayFilesClient {
    transport: gateway_http::GatewayTransport,
}

impl GatewayFilesClient {
    pub fn new(transport: gateway_http::GatewayTransport) -> Self {
        Self { transport }
    }
}

#[cfg(test)]
mod test_support;
