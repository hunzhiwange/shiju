//! Authorized native directory and provider publication helpers.
mod error;
pub use error::AggregationApiError;

#[cfg(not(target_arch = "wasm32"))]
pub mod aggregation_omo;

#[cfg(not(target_arch = "wasm32"))]
pub mod aggregation_omp;

#[cfg(not(target_arch = "wasm32"))]
pub mod aggregation_pi;

#[cfg(target_os = "macos")]
fn sign_revision(bytes: &[u8]) -> Result<String, axum::http::StatusCode> {
    use axum::http::StatusCode;
    use ring::hmac;
    use std::sync::LazyLock;

    static KEY: LazyLock<Result<hmac::Key, StatusCode>> = LazyLock::new(|| {
        let mut bytes = [0u8; 32];
        getrandom::fill(&mut bytes).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        Ok(hmac::Key::new(hmac::HMAC_SHA256, &bytes))
    });
    let key = KEY.as_ref().map_err(|status| *status)?;
    Ok(hex::encode(hmac::sign(key, bytes).as_ref()))
}
