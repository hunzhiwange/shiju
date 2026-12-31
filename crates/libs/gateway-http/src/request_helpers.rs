use serde::Serialize;
use serde::de::DeserializeOwned;

use super::GatewayTransport;
use crate::http::{
    apply_request_context, log_request, log_request_succeeded, parse_json_response, response_error,
    transport_error,
};
#[cfg(not(target_arch = "wasm32"))]
use gateway_endpoint::GatewayEndpoint;

impl GatewayTransport {
    fn json_request(&self, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        let git = vw_api_transport::is_git_request(method.as_str(), path);
        let request = self.client.request(method, format!("{}{}", self.endpoint.base_url(), path));
        if git {
            request.timeout(std::time::Duration::from_secs(vw_api_transport::GIT_TIMEOUT_SECS))
        } else {
            request
        }
    }

    pub async fn get_json<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(String, String)],
    ) -> Result<T, String> {
        log_request::<()>("GET", &self.endpoint, path, query, None);
        let request = self.json_request(reqwest::Method::GET, path).query(query);
        let response = apply_request_context(request, &self.endpoint)
            .send()
            .await
            .map_err(|err| transport_error("GET", &self.endpoint, path, err))?;
        parse_json_response("GET", &self.endpoint, path, response).await
    }

    pub async fn post_json<B: Serialize, T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(String, String)],
        body: &B,
    ) -> Result<T, String> {
        log_request("POST", &self.endpoint, path, query, Some(body));
        let request = self.json_request(reqwest::Method::POST, path).query(query).json(body);
        let response = apply_request_context(request, &self.endpoint)
            .send()
            .await
            .map_err(|err| transport_error("POST", &self.endpoint, path, err))?;
        parse_json_response("POST", &self.endpoint, path, response).await
    }

    pub async fn patch_json<B: Serialize, T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(String, String)],
        body: &B,
    ) -> Result<T, String> {
        log_request("PATCH", &self.endpoint, path, query, Some(body));
        let request = self
            .client
            .patch(format!("{}{}", self.endpoint.base_url(), path))
            .query(query)
            .json(body);
        let response = apply_request_context(request, &self.endpoint)
            .send()
            .await
            .map_err(|err| transport_error("PATCH", &self.endpoint, path, err))?;
        parse_json_response("PATCH", &self.endpoint, path, response).await
    }

    pub async fn put_json<B: Serialize, T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(String, String)],
        body: &B,
    ) -> Result<T, String> {
        log_request("PUT", &self.endpoint, path, query, Some(body));
        let request = self
            .client
            .put(format!("{}{}", self.endpoint.base_url(), path))
            .query(query)
            .json(body);
        let response = apply_request_context(request, &self.endpoint)
            .send()
            .await
            .map_err(|err| transport_error("PUT", &self.endpoint, path, err))?;
        parse_json_response("PUT", &self.endpoint, path, response).await
    }

    pub async fn delete_empty(&self, path: &str, query: &[(String, String)]) -> Result<(), String> {
        log_request::<()>("DELETE", &self.endpoint, path, query, None);
        let request =
            self.client.delete(format!("{}{}", self.endpoint.base_url(), path)).query(query);
        let response = apply_request_context(request, &self.endpoint)
            .send()
            .await
            .map_err(|err| transport_error("DELETE", &self.endpoint, path, err))?;
        if !response.status().is_success() {
            return Err(response_error("DELETE", &self.endpoint, path, response).await);
        }
        log_request_succeeded("DELETE", &self.endpoint, path);
        Ok(())
    }

    pub async fn delete_json<B: Serialize, T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(String, String)],
        body: &B,
    ) -> Result<T, String> {
        log_request("DELETE", &self.endpoint, path, query, Some(body));
        let request = self.json_request(reqwest::Method::DELETE, path).query(query).json(body);
        let response = apply_request_context(request, &self.endpoint)
            .send()
            .await
            .map_err(|err| transport_error("DELETE", &self.endpoint, path, err))?;
        parse_json_response("DELETE", &self.endpoint, path, response).await
    }

    pub async fn get_json_with_404<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(String, String)],
    ) -> Result<Option<T>, String> {
        log_request::<()>("GET", &self.endpoint, path, query, None);
        let request = self.client.get(format!("{}{}", self.endpoint.base_url(), path)).query(query);
        let response = apply_request_context(request, &self.endpoint)
            .send()
            .await
            .map_err(|err| transport_error("GET", &self.endpoint, path, err))?;

        if response.status().is_success() {
            response.json::<Option<T>>().await.map_err(|err| {
                let msg = err.to_string();
                tracing::error!(
                    target: "vw_gateway_client",
                    method = "GET",
                    endpoint = %self.endpoint.describe(),
                    path = path,
                    error = %msg,
                    "gateway response JSON decode failed"
                );
                msg
            })
        } else if response.status() == reqwest::StatusCode::NOT_FOUND {
            Ok(None)
        } else {
            Err(response_error("GET", &self.endpoint, path, response).await)
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn pooled_blocking_client(is_loopback: bool) -> Result<reqwest::blocking::Client, String> {
    use std::sync::OnceLock;

    static BLOCKING_STANDARD_REMOTE: OnceLock<Result<reqwest::blocking::Client, String>> =
        OnceLock::new();
    static BLOCKING_STANDARD_LOOPBACK: OnceLock<Result<reqwest::blocking::Client, String>> =
        OnceLock::new();
    let slot = if is_loopback { &BLOCKING_STANDARD_LOOPBACK } else { &BLOCKING_STANDARD_REMOTE };
    slot.get_or_init(|| {
        let builder = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(crate::http::REQUEST_TIMEOUT_SECS));
        let builder = if is_loopback { builder.no_proxy() } else { builder };
        builder.build().map_err(|err| err.to_string())
    })
    .clone()
}

#[cfg(not(target_arch = "wasm32"))]
pub fn get_json_blocking<T: DeserializeOwned>(
    endpoint: &GatewayEndpoint,
    path: &str,
    query: &[(String, String)],
) -> Result<T, String> {
    use crate::http::{apply_blocking_request_context, response_error_blocking};

    log_request::<()>("GET", endpoint, path, query, None);
    let client = pooled_blocking_client(endpoint.is_loopback())?;
    let request = client.get(format!("{}{}", endpoint.base_url(), path)).query(query);
    let response = apply_blocking_request_context(request, endpoint)
        .send()
        .map_err(|err| transport_error("GET", endpoint, path, err))?;
    if !response.status().is_success() {
        return Err(response_error_blocking("GET", endpoint, path, response));
    }
    log_request_succeeded("GET", endpoint, path);
    response.json().map_err(|err| {
        let msg = err.to_string();
        tracing::error!(
            target: "vw_gateway_client",
            method = "GET",
            endpoint = %endpoint.describe(),
            path = path,
            error = %msg,
            "gateway response JSON decode failed"
        );
        msg
    })
}

#[cfg(test)]
#[path = "request_helpers_tests.rs"]
mod request_helpers_tests;
