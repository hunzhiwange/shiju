#[derive(Debug, Clone)]
pub struct ServeOptions {
    pub hostname: String,

    pub port: u16,

    pub cors: Vec<String>,
}

impl Default for ServeOptions {
    fn default() -> Self {
        Self { hostname: "127.0.0.1".to_string(), port: 4099, cors: Vec::new() }
    }
}

#[cfg(test)]
#[path = "options_tests.rs"]
mod options_tests;
