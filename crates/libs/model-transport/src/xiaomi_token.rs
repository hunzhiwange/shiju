//! Official Xiaomi MiMo Token Plan deployments and credential format.
pub struct Region {
    pub provider: &'static str,
    pub base: &'static str,
    pub environment_key: &'static str,
}

pub const REGIONS: [Region; 3] = [
    Region {
        provider: "xiaomi-token-plan-cn",
        base: "https://token-plan-cn.xiaomimimo.com/v1",
        environment_key: "XIAOMI_TOKEN_PLAN_CN_API_KEY",
    },
    Region {
        provider: "xiaomi-token-plan-sgp",
        base: "https://token-plan-sgp.xiaomimimo.com/v1",
        environment_key: "XIAOMI_TOKEN_PLAN_SGP_API_KEY",
    },
    Region {
        provider: "xiaomi-token-plan-ams",
        base: "https://token-plan-ams.xiaomimimo.com/v1",
        environment_key: "XIAOMI_TOKEN_PLAN_AMS_API_KEY",
    },
];

pub fn region(provider: &str) -> Option<&'static Region> {
    REGIONS.iter().find(|region| region.provider == provider)
}

pub fn accepts_key(provider: &str, key: &str) -> bool {
    let key = key.trim();
    let suffix = key.strip_prefix("tp-").or_else(|| key.strip_prefix("ttp-"));
    if region(provider).is_some() {
        suffix.is_some_and(|suffix| !suffix.is_empty())
            && key.bytes().all(|byte| byte.is_ascii_graphic())
    } else {
        provider != "xiaomi" || !model_types::has_xiaomi_token_plan_prefix(key)
    }
}

#[cfg(feature = "test-support")]
tokio::task_local! {
    static FIXTURE: (reqwest::Url, reqwest::Url);
}

#[cfg(feature = "test-support")]
pub async fn with_loopback<T>(
    base: &str,
    address: std::net::SocketAddr,
    test: impl std::future::Future<Output = T>,
) -> T {
    assert!(address.ip().is_loopback() && address.port() != 0);
    assert!(REGIONS.iter().any(|region| region.base == base));
    let upstream = reqwest::Url::parse(base).unwrap();
    let fixture = reqwest::Url::parse(&format!("http://{address}")).unwrap();
    FIXTURE.scope((upstream, fixture), test).await
}

#[cfg(feature = "test-support")]
pub fn use_loopback(url: &mut reqwest::Url) {
    let _ = FIXTURE.try_with(|(upstream, fixture)| {
        if url.origin() == upstream.origin()
            && matches!(url.path(), "/v1/models" | "/v1/chat/completions")
        {
            let mut fixture = fixture.clone();
            fixture.set_path(url.path());
            *url = fixture;
        }
    });
}

#[cfg(test)]
#[path = "xiaomi_token_tests.rs"]
mod tests;
