use reqwest::Client;
use std::time::Duration;
use vw_api_app_auth::AuthErrorCode;

pub struct KimiDeviceAuth {
    pub(super) client: Client,
}

impl KimiDeviceAuth {
    pub fn new() -> Result<Self, AuthErrorCode> {
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(30))
            .user_agent(format!("shiju/{}", product_version::VERSION))
            .build()
            .map_err(|_| AuthErrorCode::ExecutionHostUnavailable)?;
        Ok(Self { client })
    }
}
