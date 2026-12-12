#[derive(serde::Deserialize)]
pub struct WebhookBody {
    pub message: String,
}

#[derive(serde::Deserialize)]
pub struct AgentBody {
    pub message: String,
}

#[cfg(test)]
#[path = "types_tests.rs"]
mod types_tests;

#[cfg(test)]
#[path = "request_body_tests.rs"]
mod request_body_tests;
