#[derive(Debug, Clone)]
pub struct WebSearchSettingsState {
    pub enabled: bool,
    pub provider: String,
    pub api_key_input: String,
    pub api_url_input: String,
    pub brave_api_key_input: String,
    pub max_results_input: String,
    pub timeout_secs_input: String,
    pub user_agent: String,
    pub show_help_modal: bool,
    pub save_error: Option<String>,
}

impl Default for WebSearchSettingsState {
    fn default() -> Self {
        let config = config_tools::WebSearchConfig::default();
        Self {
            enabled: config.enabled,
            provider: config.provider,
            api_key_input: String::new(),
            api_url_input: String::new(),
            brave_api_key_input: String::new(),
            max_results_input: config.max_results.to_string(),
            timeout_secs_input: config.timeout_secs.to_string(),
            user_agent: config.user_agent,
            show_help_modal: false,
            save_error: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct HttpRequestSettingsState {
    pub enabled: bool,
    pub allowed_domains: Vec<String>,
    pub new_allowed_domain_input: String,
    pub max_response_size: u32,
    pub timeout_secs: u32,
    pub user_agent: String,
    pub save_error: Option<String>,
}

impl Default for HttpRequestSettingsState {
    fn default() -> Self {
        let config = config_tools::HttpRequestConfig::default();
        Self {
            enabled: config.enabled,
            allowed_domains: config.allowed_domains,
            new_allowed_domain_input: String::new(),
            max_response_size: 1_000_000,
            timeout_secs: 30,
            user_agent: config.user_agent,
            save_error: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProxySettingsState {
    pub enabled: bool,
    pub http_proxy: String,
    pub https_proxy: String,
    pub all_proxy: String,
    pub no_proxy_input: String,
    pub no_proxy_draft: String,
    pub scope: config_proxy::ProxyScope,
    pub services_input: String,
    pub services_draft: String,
    pub show_help_modal: bool,
    pub save_error: Option<String>,
}

impl Default for ProxySettingsState {
    fn default() -> Self {
        Self {
            enabled: false,
            http_proxy: String::new(),
            https_proxy: String::new(),
            all_proxy: String::new(),
            no_proxy_input: String::new(),
            no_proxy_draft: String::new(),
            scope: config_proxy::ProxyScope::Vibewindow,
            services_input: String::new(),
            services_draft: String::new(),
            show_help_modal: false,
            save_error: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct TunnelSettingsState {
    pub provider: String,
    pub cloudflare_token: String,
    pub tailscale_funnel: bool,
    pub tailscale_hostname: String,
    pub ngrok_auth_token: String,
    pub ngrok_domain: String,
    pub custom_start_command: String,
    pub custom_health_url: String,
    pub custom_url_pattern: String,
    pub save_error: Option<String>,
}

impl Default for TunnelSettingsState {
    fn default() -> Self {
        Self {
            provider: "none".to_string(),
            cloudflare_token: String::new(),
            tailscale_funnel: false,
            tailscale_hostname: String::new(),
            ngrok_auth_token: String::new(),
            ngrok_domain: String::new(),
            custom_start_command: String::new(),
            custom_health_url: String::new(),
            custom_url_pattern: String::new(),
            save_error: None,
        }
    }
}
