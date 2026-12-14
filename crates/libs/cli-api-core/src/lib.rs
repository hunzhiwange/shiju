use std::path::PathBuf;

use anyhow::{Result, bail};
use clap::{Args, ValueEnum};

pub mod context;
pub mod input;
pub mod output;

#[derive(Args, Debug)]
pub struct ApiOptions {
    #[arg(long, global = true)]
    host: Option<String>,

    #[arg(long, global = true)]
    port: Option<u16>,

    #[arg(long, global = true, value_parser = parse_required_scope_id)]
    platform: Option<String>,

    #[arg(long, global = true, value_parser = parse_required_scope_id)]
    company: Option<String>,

    #[arg(long, global = true, conflicts_with = "skey_file")]
    skey_env: Option<String>,

    #[arg(long, global = true, conflicts_with = "skey_env")]
    skey_file: Option<PathBuf>,

    #[arg(long, global = true)]
    directory: Option<String>,

    #[arg(long, global = true, value_enum, default_value_t = ApiOutputFormat::Json)]
    output: ApiOutputFormat,

    #[arg(long, global = true)]
    yes: bool,
}

impl ApiOptions {
    pub fn has_explicit_gateway_connection(&self) -> bool {
        self.host.is_some()
            || self.port.is_some()
            || self.platform.is_some()
            || self.company.is_some()
            || self.skey_env.is_some()
            || self.skey_file.is_some()
    }

    pub fn host(&self) -> &str {
        self.host.as_deref().unwrap_or("127.0.0.1")
    }

    pub fn port(&self) -> u16 {
        self.port.unwrap_or(vw_config_types::gateway::DEFAULT_GATEWAY_PORT)
    }

    pub fn platform(&self) -> &str {
        self.platform.as_deref().unwrap_or("local")
    }

    pub fn company(&self) -> &str {
        self.company.as_deref().unwrap_or("local")
    }

    pub fn directory(&self) -> Option<&str> {
        self.directory.as_deref()
    }

    pub fn output(&self) -> ApiOutputFormat {
        self.output
    }

    pub fn yes(&self) -> bool {
        self.yes
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, ValueEnum)]
pub enum ApiOutputFormat {
    Json,
    Jsonl,
}

fn parse_required_scope_id(value: &str) -> Result<String, String> {
    if value.trim().is_empty() {
        return Err("tenant scope id must not be empty".to_string());
    }
    Ok(value.to_string())
}

pub fn ensure_confirmed(yes: bool, operation: &str) -> Result<()> {
    if !yes {
        bail!("refusing dangerous operation '{operation}' without --yes");
    }
    Ok(())
}
