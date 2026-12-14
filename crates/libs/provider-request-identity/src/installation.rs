use std::env;

use crate::flag;

fn version() -> String {
    env::var("VIBEWINDOW_VERSION").unwrap_or_else(|_| "local".to_string())
}

fn channel() -> String {
    env::var("VIBEWINDOW_CHANNEL").unwrap_or_else(|_| "local".to_string())
}

pub fn user_agent() -> String {
    format!("vibewindow/{}/{}/{}", channel(), version(), flag::vibewindow_client())
}

#[cfg(test)]
#[path = "installation_tests.rs"]
mod installation_tests;
